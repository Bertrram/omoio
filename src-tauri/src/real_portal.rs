//! The player's own Portal of Power on this PC: whether one is plugged in,
//! whether an emulator can hand it to a game, and the driver that takes.
//!
//! The emulators reach a portal through libusb (own_portal.rs). Windows gives
//! it the driver of any HID device, and libusb can work through that one too
//! (`hid_driver_names`, libusb/os/windows_winusb.c), but only for what that
//! driver lets by: Windows turns away a command shorter than the portal's 32
//! bytes. So a few games on RPCS3 can use a portal as it is
//! (`own_portal::works_as_it_is`), and the rest want WinUSB on it. On the
//! player's yes Omoio puts Windows' own WinUSB on it, from the winusb.inf
//! that is in every Windows: nothing is downloaded, brought along or signed.
//! It is what Microsoft has a person do in Device Manager
//! (learn.microsoft.com/windows-hardware/drivers/usbcon/winusb-installation).
//! A button gives it Windows' usual driver back, from Windows' own input.inf.
//!
//! Changing a driver takes an administrator, so Omoio starts itself once more
//! with one of two fixed words (`To`) and Windows asks the player. That copy
//! finds the portal itself and is told nothing else, so all it can ever
//! change is a device with these USB ids.
//!
//! Which driver a portal has is asked of Windows each time and never noted
//! down: a portal has no serial number, so in another USB port it is a new
//! device on Windows' usual driver. The driver is all that changes, and it is
//! this PC's: nothing is written to the portal, which goes on working on a
//! console as it is.
//!
//! Windows says when one is plugged in or pulled out (`watch`), and the page
//! asks the player about one that needs getting ready (realPortal.ts).
//!
//! Tried on 25 December 2026 with a stand-in for the portal on Windows Server
//! 2025 and 2022, both ways, and not yet with a real one.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{w, Owned, BOOL, HSTRING};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_DriverInfPath, DEVPKEY_Device_InstallState, DEVPKEY_Device_Service, DEVPROPTYPE,
};
use windows::Win32::Devices::Usb::GUID_DEVINTERFACE_USB_DEVICE;
use windows::Win32::Foundation::{DEVPROPKEY, ERROR_DEVICE_INSTALL_BLOCKED, HWND};

use crate::omoio_log;
use crate::signed::{self, NotStarted};

/// How Windows' name for the portal starts: the PlayStation, Wii and Wii U
/// kind, wired, and the wireless one's dongle. The end of the ids is part of
/// it, so no other device and no part of one starts the same.
const PORTAL: &str = r"USB\VID_1430&PID_0150\";
/// Portals no emulator knows: the Xbox 360's, which is also the one sold for
/// PC and Mac with the first game ("The Skylanders Portal Demystified",
/// gist.github.com/skylandersNFC/5c9fb3debc11c1ea194ed6ddc9fb8faf), and an
/// Xbox One's that a player reported
/// (github.com/tsapZ/SkylandersCoreOfLight/issues/84).
const OTHERS: [&str; 2] = [r"USB\VID_1430&PID_1F17\", r"USB\VID_1430&PID_09AB\"];

/// The drivers libusb works through, by the name of their service
/// (`get_api_type`, libusb/os/windows_winusb.c). A portal on libusbK or
/// libusb0 has it from the player, and is left as it is.
const FOR_LIBUSB: [&str; 3] = ["WinUSB", "libusbK", "libusb0"];
/// Windows' driver for any HID device, by the name of its service.
const FOR_HID: &str = "HidUsb";
const WINUSB_INF: &str = "winusb.inf";
/// Where Windows has the driver of any HID device over USB.
const USUAL_INF: &str = "input.inf";
/// What winusb.inf calls the one of its drivers for any device. Its name on
/// the screen is translated, so this is what it is found by.
const ANY_DEVICE: &str = r"USB\MS_COMP_WINUSB";

/// The two things the copy with permission can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum To {
    WinUsb,
    Usual,
}

impl To {
    const ALL: [To; 2] = [To::WinUsb, To::Usual];

    fn word(self) -> &'static str {
        match self {
            To::WinUsb => "--portal-get-ready",
            To::Usual => "--portal-usual-driver",
        }
    }

    /// Only the word alone counts.
    fn asked(arguments: &[String]) -> Option<To> {
        let [word] = arguments else { return None };
        Self::ALL.into_iter().find(|to| to.word() == word)
    }
}

/// How far a change came before it stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    FindingThePortal = 1,
    ReadingTheInf,
    ChoosingTheDriver,
    Installing,
    Checking,
}

/// How the copy with permission ended. It writes nothing itself, not even in
/// the log, and says it all in its exit code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    Done,
    /// Windows takes the driver when the portal is plugged in again, or when
    /// the PC restarts.
    Replug,
    /// With Windows' own error, or 0 where it gave none.
    Stopped(Step, u32),
    /// It ended some other way.
    Unknown(u32),
}

/// Set in an exit code for one of Windows' setup errors, which are 0xE000xxxx
/// (`APPLICATION_ERROR_MASK | ERROR_SEVERITY_ERROR`, SetupAPI.h). Any other
/// fits in 16 bits.
const SETUP_ERROR: u32 = 1 << 16;

impl Ending {
    fn code(self) -> u32 {
        match self {
            Ending::Done => 0,
            Ending::Replug => 1,
            Ending::Stopped(step, error) => {
                let setup = if error >> 16 == 0xE000 { SETUP_ERROR } else { 0 };
                (step as u32) << 20 | setup | error & 0xFFFF
            }
            Ending::Unknown(code) => code,
        }
    }

    fn from_code(code: u32) -> Ending {
        use Step::*;
        let step = [FindingThePortal, ReadingTheInf, ChoosingTheDriver, Installing, Checking]
            .into_iter()
            .find(|&step| step as u32 == code >> 20);
        match (code, step) {
            (0, _) => Ending::Done,
            (1, _) => Ending::Replug,
            (_, Some(step)) => {
                Ending::Stopped(step, code & 0xFFFF | if code & SETUP_ERROR != 0 { 0xE000_0000 } else { 0 })
            }
            _ => Ending::Unknown(code),
        }
    }
}

/// Does what one of the two words asks and gives the code to end with, or
/// `None` in an Omoio started any other way. First of all in `main`, so the
/// copy with permission opens no window and reads no file of the player's.
pub fn asked_to_change() -> Option<i32> {
    let arguments: Vec<String> = std::env::args_os().skip(1).map(|each| each.to_string_lossy().into_owned()).collect();
    To::asked(&arguments).map(|to| change_driver(to).code() as i32)
}

// ---- what Windows says ----

/// The driver one portal has now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Driver {
    service: String,
    inf: String,
    /// It runs, and Windows waits for nothing. libusb passes over a device
    /// whose install state isn't 0 (windows_winusb.c, `SPDRP_INSTALL_STATE`).
    runs: bool,
}

impl Driver {
    fn for_libusb(&self) -> bool {
        FOR_LIBUSB.iter().any(|service| self.service.eq_ignore_ascii_case(service))
    }

    /// Whether it is Windows' own WinUSB, which Omoio puts there and may take
    /// away. One from a program such as Zadig has an inf of its own.
    fn is_windows_winusb(&self) -> bool {
        self.service.eq_ignore_ascii_case(FOR_LIBUSB[0]) && self.inf.eq_ignore_ascii_case(WINUSB_INF)
    }
}

/// Which of the USB devices Windows knows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    PluggedIn,
    /// Also those that were in a port once.
    Ever,
}

/// Windows' names for the USB devices. It only reads a list Windows keeps,
/// and opens no device.
fn usb_devices(which: Which) -> Vec<String> {
    let present = if which == Which::PluggedIn { CM_GETIDLIST_FILTER_PRESENT } else { 0 };
    let which = CM_GETIDLIST_FILTER_ENUMERATOR | present;
    let mut size = 0;
    // The first call says how much room the second needs, and the second is
    // given that much. A device that came in between makes it fail, and the
    // next look finds it.
    let list = unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut size, w!("USB"), which) != CR_SUCCESS {
            return Vec::new();
        }
        let mut list = vec![0u16; size as usize];
        if CM_Get_Device_ID_ListW(w!("USB"), &mut list, which) != CR_SUCCESS {
            return Vec::new();
        }
        list
    };
    list.split(|&unit| unit == 0).filter(|id| !id.is_empty()).map(String::from_utf16_lossy).collect()
}

fn starts_with(id: &str, start: &str) -> bool {
    id.get(..start.len()).is_some_and(|own| own.eq_ignore_ascii_case(start))
}

/// The portals among the devices, by the ids alone.
fn portals(devices: &[String]) -> Vec<&String> {
    devices.iter().filter(|id| starts_with(id, PORTAL)).collect()
}

fn driver_of(id: &str) -> Driver {
    let mut node = 0;
    let (mut status, mut problem) = (CM_DEVNODE_STATUS_FLAGS(0), CM_PROB(0));
    // Fills in the numbers handed over. "Phantom" finds one that isn't plugged
    // in too, and that has no status.
    let started = unsafe {
        if CM_Locate_DevNodeW(&mut node, &HSTRING::from(id), CM_LOCATE_DEVNODE_PHANTOM) != CR_SUCCESS {
            return Driver::default();
        }
        CM_Get_DevNode_Status(&mut status, &mut problem, node, 0) == CR_SUCCESS
            && status.0 & DN_STARTED.0 != 0
            && status.0 & (DN_HAS_PROBLEM.0 | DN_NEED_RESTART.0) == 0
    };
    Driver {
        service: text(&property(node, &DEVPKEY_Device_Service)),
        inf: text(&property(node, &DEVPKEY_Device_DriverInfPath)),
        runs: started && property(node, &DEVPKEY_Device_InstallState).iter().all(|&byte| byte == 0),
    }
}

/// Empty when the device hasn't got it.
fn property(node: u32, key: &DEVPROPKEY) -> Vec<u8> {
    // Longer than a service's name or an inf's can be.
    let mut room = vec![0u8; 1024];
    let (mut size, mut kind) = (room.len() as u32, DEVPROPTYPE(0));
    // Writes no more than the size it is given, and says how much it wrote.
    let read = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(room.as_mut_ptr()), &mut size, 0) };
    room.truncate(if read == CR_SUCCESS { size as usize } else { 0 });
    room
}

fn text(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    until_zero(&units)
}

fn until_zero(units: &[u16]) -> String {
    String::from_utf16_lossy(units.split(|&unit| unit == 0).next().unwrap_or_default())
}

// ---- plugging in and pulling out ----

/// What Windows said about a portal.
struct Heard {
    id: String,
    plugged_in: bool,
}

/// Windows' word on the portals, for as long as this is kept.
struct Listening {
    // Let go of first, which waits for a call under way to end.
    _registration: Owned<HCMNOTIFICATION>,
    _tells: Box<Sender<Heard>>,
}

/// Has Windows say when a portal is plugged in or pulled out. It calls `heard`
/// for every USB device, on a thread of its own.
fn listen() -> Result<(Listening, Receiver<Heard>), CONFIGRET> {
    let (tells, hears) = channel();
    // Boxed, so it stays where Windows was told it is.
    let tells = Box::new(tells);
    let filter = CM_NOTIFY_FILTER {
        cbSize: std::mem::size_of::<CM_NOTIFY_FILTER>() as u32,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        u: CM_NOTIFY_FILTER_0 { DeviceInterface: CM_NOTIFY_FILTER_0_0 { ClassGuid: GUID_DEVINTERFACE_USB_DEVICE } },
        ..Default::default()
    };
    let mut registration = HCMNOTIFICATION(std::ptr::null_mut());
    // The sender outlives the registration, as `Listening` lets go of them in
    // that order.
    let listening = unsafe {
        match CM_Register_Notification(&filter, Some((&raw const *tells).cast()), Some(heard), &mut registration) {
            CR_SUCCESS => Listening { _registration: Owned::new(registration), _tells: tells },
            why => return Err(why),
        }
    };
    Ok((listening, hears))
}

unsafe extern "system" fn heard(
    _: HCMNOTIFICATION,
    tells: *const core::ffi::c_void,
    what: CM_NOTIFY_ACTION,
    about: *const CM_NOTIFY_EVENT_DATA,
    size: u32,
) -> u32 {
    /// The device's link is written on from the last field, past the
    /// struct's end.
    const LINK: usize =
        std::mem::offset_of!(CM_NOTIFY_EVENT_DATA, u) + std::mem::offset_of!(CM_NOTIFY_EVENT_DATA_0_0, SymbolicLink);
    let arrived = what == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL;
    if arrived || what == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL {
        let link = std::slice::from_raw_parts(about.cast::<u8>().add(LINK).cast::<u16>(), (size as usize).saturating_sub(LINK) / 2);
        if let Some(id) = portal_in(&until_zero(link)) {
            // A change of driver takes the portal away and brings it back, and
            // that is not the player plugging it in.
            let plugged_in = arrived && !is_changing();
            let _ = (*tells.cast::<Sender<Heard>>()).send(Heard { id, plugged_in });
        }
    }
    // ERROR_SUCCESS, which these two are to be answered with.
    0
}

/// The portal a link such as `\\?\USB#VID_1430&PID_0150#5&2d5a6e&0&3#{guid}`
/// leads to, whatever kind it is.
fn portal_in(link: &str) -> Option<String> {
    let (device, _) = link.strip_prefix(r"\\?\")?.rsplit_once('#')?;
    let id = device.replace('#', r"\");
    (starts_with(&id, PORTAL) || OTHERS.iter().any(|start| starts_with(&id, start))).then_some(id)
}

/// Tells the page of every portal plugged in (true) or pulled out (false), for
/// as long as Omoio runs. It sleeps until Windows says something.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || match listen() {
        Ok((_listening, hears)) => pass_on(&hears, has_settled, |plugged_in| {
            let _ = app.emit("portal-plugged", plugged_in);
        }),
        // One that is there as Omoio starts is found without this.
        Err(why) => omoio_log::line(&format!("Portal: Windows won't say when one is plugged in, {why:?}")),
    });
}

/// How long a portal is waited for: Windows takes a while over one it hasn't
/// met before.
const SETTLES_EVERY: Duration = Duration::from_millis(250);
const SETTLES_IN: u32 = 60;

/// Tells of what was heard once Windows is done with it, and of all that came
/// meanwhile as one.
fn pass_on(hears: &Receiver<Heard>, settled: impl Fn(&Heard) -> bool, tell: impl Fn(bool)) {
    while let Ok(mut last) = hears.recv() {
        let mut plugged_in = last.plugged_in;
        for _ in 0..SETTLES_IN {
            for next in hears.try_iter() {
                plugged_in |= next.plugged_in;
                last = next;
            }
            if settled(&last) {
                break;
            }
            std::thread::sleep(SETTLES_EVERY);
        }
        tell(plugged_in);
    }
}

/// Whether a portal that came runs on its driver, or one that went is gone.
fn has_settled(heard: &Heard) -> bool {
    let here = usb_devices(Which::PluggedIn).iter().any(|id| id.eq_ignore_ascii_case(&heard.id));
    if heard.plugged_in {
        !here || driver_of(&heard.id).runs
    } else {
        !here || is_changing()
    }
}

// ---- the change, in the copy with permission ----

fn stopped(step: Step) -> impl Fn(windows::core::Error) -> Ending {
    move |error| {
        // Windows' plain errors come wrapped as 0x8007xxxx, its setup errors
        // as they are (`HRESULT::from_win32`).
        let code = error.code().0 as u32;
        Ending::Stopped(step, if code >> 16 == 0x8007 { code & 0xFFFF } else { code })
    }
}

fn change_driver(to: To) -> Ending {
    let devices = usb_devices(Which::PluggedIn);
    let found = portals(&devices);
    if found.is_empty() {
        return Ending::Stopped(Step::FindingThePortal, 0);
    }
    let mut ending = Ending::Done;
    for id in found {
        let driver = driver_of(id);
        let one = match to {
            To::WinUsb if driver.for_libusb() => continue,
            To::Usual if !driver.is_windows_winusb() => continue,
            To::WinUsb => use_winusb(id),
            To::Usual => use_usual(id),
        };
        match one {
            Ok(()) => {}
            Err(Ending::Replug) => ending = Ending::Replug,
            Err(why) => return why,
        }
    }
    if to == To::Usual {
        forget_other_ports(&devices);
    }
    ending
}

/// To Windows a portal in another USB port is another device, which keeps the
/// driver Omoio put there. Those not plugged in now are forgotten, so the
/// portal starts out there on its usual driver. One that can't be is left,
/// and the button is there again when the portal is.
fn forget_other_ports(here: &[String]) {
    let ever = usb_devices(Which::Ever);
    for id in portals(&ever) {
        if here.iter().any(|now| now.eq_ignore_ascii_case(id)) || !driver_of(id).is_windows_winusb() {
            continue;
        }
        let Ok(set) = empty_set() else { return };
        let mut restart = BOOL(0);
        // The set lives to the end of this. Without a place for `restart`
        // Windows would show a question of its own.
        unsafe {
            if let Ok(portal) = open(*set, id, 0) {
                let _ = DiUninstallDevice(HWND::default(), *set, &portal, 0, Some(&mut restart));
            }
        }
    }
}

/// Puts Windows' own WinUSB on this portal. Until the install nothing of the
/// portal's is changed, and one that goes wrong is taken back.
fn use_winusb(id: &str) -> Result<(), Ending> {
    let set = empty_set()?;
    // A device's list holds only drivers for its own class, and the portal's
    // is another than WinUSB's. So the list is made for a set with no class,
    // and the portal takes it over as it is opened (`DIOD_INHERIT_CLASSDRVS`).
    // The set lives to the end of this.
    let (portal, driver) = unsafe {
        list_drivers(*set, None, WINUSB_INF, SPDIT_CLASSDRIVER)?;
        let portal = open(*set, id, DIOD_INHERIT_CLASSDRVS)?;
        (portal, for_any_device(*set, &portal)?)
    };
    let installed = install(*set, &portal, &driver);
    let ending = match installed {
        Ok(()) if settles(id, |driver| driver.for_libusb()) => return Ok(()),
        Ok(()) => Ending::Stopped(Step::Checking, 0),
        // The driver is chosen and waits. Taking it back would wait as well.
        Err(Ending::Replug) => return Err(Ending::Replug),
        Err(why) => why,
    };
    let _ = use_usual(id);
    Err(ending)
}

/// Puts Windows' driver for any HID device on this portal. Windows isn't left
/// to choose: it would take one a program such as Zadig once left on the PC,
/// which names the portal and so fits better.
fn use_usual(id: &str) -> Result<(), Ending> {
    let set = empty_set()?;
    // The set lives to the end of this.
    let (portal, driver) = unsafe {
        let mut portal = open(*set, id, 0)?;
        // Only what fits the portal is listed, and in input.inf that is one.
        list_drivers(*set, Some(&mut portal), USUAL_INF, SPDIT_COMPATDRIVER)?;
        let mut driver = no_driver();
        SetupDiEnumDriverInfoW(*set, Some(&portal), SPDIT_COMPATDRIVER, 0, &mut driver)
            .map_err(stopped(Step::ChoosingTheDriver))?;
        (portal, driver)
    };
    install(*set, &portal, &driver)?;
    if settles(id, |driver| !driver.for_libusb()) {
        Ok(())
    } else {
        Err(Ending::Replug)
    }
}

fn empty_set() -> Result<Owned<HDEVINFO>, Ending> {
    // A set of our own, let go of when `Owned` goes.
    unsafe { SetupDiCreateDeviceInfoList(None, None).map(|set| Owned::new(set)) }.map_err(stopped(Step::FindingThePortal))
}

unsafe fn open(set: HDEVINFO, id: &str, how: u32) -> Result<SP_DEVINFO_DATA, Ending> {
    let mut portal = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
    SetupDiOpenDeviceInfoW(set, &HSTRING::from(id), None, how, Some(&mut portal))
        .map_err(stopped(Step::FindingThePortal))?;
    Ok(portal)
}

unsafe fn install_params(set: HDEVINFO, of: Option<*const SP_DEVINFO_DATA>) -> windows::core::Result<SP_DEVINSTALL_PARAMS_W> {
    let mut how =
        SP_DEVINSTALL_PARAMS_W { cbSize: std::mem::size_of::<SP_DEVINSTALL_PARAMS_W>() as u32, ..Default::default() };
    SetupDiGetDeviceInstallParamsW(set, of, &mut how)?;
    Ok(how)
}

/// Lists the drivers of one of Windows' own infs, for the whole set or for one
/// portal in it.
unsafe fn list_drivers(
    set: HDEVINFO,
    of: Option<*mut SP_DEVINFO_DATA>,
    inf: &str,
    kind: SETUP_DI_DRIVER_TYPE,
) -> Result<(), Ending> {
    let list = stopped(Step::ReadingTheInf);
    let known = of.map(|portal| portal.cast_const());
    let mut how = install_params(set, known).map_err(&list)?;
    how.Flags |= DI_ENUMSINGLEINF;
    // Asked for with plug and play devices, whose drivers an inf may leave
    // out of the list (SP_DEVINSTALL_PARAMS).
    how.FlagsEx |= DI_FLAGSEX_ALLOWEXCLUDEDDRVS;
    let inf = windows_inf(inf);
    how.DriverPath[..inf.len()].copy_from_slice(&inf);
    SetupDiSetDeviceInstallParamsW(set, known, &how).map_err(&list)?;
    SetupDiBuildDriverInfoList(set, of, kind).map_err(&list)
}

/// For Windows to fill in, which it is told the size of.
fn no_driver() -> SP_DRVINFO_DATA_V2_W {
    SP_DRVINFO_DATA_V2_W { cbSize: std::mem::size_of::<SP_DRVINFO_DATA_V2_W>() as u32, ..Default::default() }
}

/// Windows' own copy. Asked of Windows, since any program of the player's can
/// change what this copy's surroundings call the folder.
fn windows_inf(name: &str) -> Vec<u16> {
    use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut folder = [0u16; 200];
    // Writes no more than it has room for, and says how much it wrote.
    let length = unsafe { GetSystemWindowsDirectoryW(Some(&mut folder)) } as usize;
    let folder = String::from_utf16_lossy(folder.get(..length).unwrap_or_default());
    format!("{folder}\\INF\\{name}").encode_utf16().collect()
}

/// The driver in the portal's list for any device, by its hardware id.
unsafe fn for_any_device(set: HDEVINFO, portal: &SP_DEVINFO_DATA) -> Result<SP_DRVINFO_DATA_V2_W, Ending> {
    /// Windows writes the ids on from the last field, past the struct's end.
    #[repr(C)]
    struct Detail {
        known: SP_DRVINFO_DETAIL_DATA_W,
        ids: [u16; 1024],
    }
    const IDS: usize = std::mem::offset_of!(SP_DRVINFO_DETAIL_DATA_W, HardwareID);

    for at in 0.. {
        let mut driver = no_driver();
        SetupDiEnumDriverInfoW(set, Some(portal), SPDIT_CLASSDRIVER, at, &mut driver)
            .map_err(stopped(Step::ChoosingTheDriver))?;
        let mut detail = Detail { known: Default::default(), ids: [0; 1024] };
        detail.known.cbSize = std::mem::size_of::<SP_DRVINFO_DETAIL_DATA_W>() as u32;
        let start = &raw mut detail;
        let size = std::mem::size_of::<Detail>();
        if SetupDiGetDriverInfoDetailW(set, Some(portal), &driver, Some(start.cast()), size as u32, None).is_err() {
            continue;
        }
        let ids = std::slice::from_raw_parts(start.cast::<u8>().add(IDS).cast::<u16>(), (size - IDS) / 2);
        if until_zero(ids).eq_ignore_ascii_case(ANY_DEVICE) {
            return Ok(driver);
        }
    }
    unreachable!("the list ends in an error")
}

/// Installs this driver on the portal.
fn install(set: HDEVINFO, portal: &SP_DEVINFO_DATA, driver: &SP_DRVINFO_DATA_V2_W) -> Result<(), Ending> {
    let mut restart = BOOL(0);
    // Without a place for `restart` Windows would show a question of its own.
    unsafe {
        let mut how = install_params(set, Some(portal)).map_err(stopped(Step::Installing))?;
        how.Flags |= DI_QUIETINSTALL;
        SetupDiSetDeviceInstallParamsW(set, Some(portal), &how).map_err(stopped(Step::Installing))?;
        DiInstallDevice(
            None,
            set,
            portal,
            Some(driver),
            DIINSTALLDEVICE_FLAGS(0),
            Some(&mut restart),
        )
        .map_err(stopped(Step::Installing))?;
    }
    if restart.as_bool() {
        Err(Ending::Replug)
    } else {
        Ok(())
    }
}

/// Whether the portal comes to run on the right driver. Windows starts it
/// anew, which can take a few seconds.
fn settles(id: &str, right: impl Fn(&Driver) -> bool) -> bool {
    (0..40).any(|look| {
        if look > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        let driver = driver_of(id);
        driver.runs && right(&driver)
    })
}

// ---- what the player is told ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    NotPluggedIn,
    NeedsGettingReady,
    Ready,
    /// More than one is plugged in, and only some are ready.
    NotAllReady,
    /// It has the driver and doesn't run on it yet.
    Replug,
    /// Only a portal no emulator knows is plugged in.
    WrongKind,
    /// Not looked for, since a game runs.
    GameRuns,
}

/// What a button beside it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Can {
    GetReady,
    PutBack,
}

/// The player's portal as every screen shows it. The page has the same in
/// api.ts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RealPortal {
    pub state: State,
    /// The state in a few words, and what to know about it.
    pub short: &'static str,
    pub text: String,
    /// What else to know, for the pages. The card leaves it out.
    pub more: String,
    pub can: Option<Can>,
}

/// A game gets every portal plugged in, so all of them have to be ready.
fn state(devices: &[String], driver_of: impl Fn(&str) -> Driver) -> (State, Option<Can>) {
    let drivers: Vec<Driver> = portals(devices).into_iter().map(|id| driver_of(id)).collect();
    let put_back = drivers.iter().any(Driver::is_windows_winusb).then_some(Can::PutBack);
    if drivers.is_empty() {
        let other = devices.iter().any(|id| OTHERS.iter().any(|start| starts_with(id, start)));
        (if other { State::WrongKind } else { State::NotPluggedIn }, None)
    } else if !drivers.iter().any(Driver::for_libusb) {
        (State::NeedsGettingReady, Some(Can::GetReady))
    } else if !drivers.iter().all(Driver::for_libusb) {
        (State::NotAllReady, put_back)
    } else if drivers.iter().all(|driver| driver.runs) {
        (State::Ready, put_back)
    } else {
        (State::Replug, put_back)
    }
}

/// The same for a game that can use a portal on Windows' usual driver, where
/// one that runs on it is as good as ready.
fn state_as_it_is(devices: &[String], driver_of: impl Fn(&str) -> Driver) -> State {
    let usable = |driver: &Driver| driver.runs && (driver.for_libusb() || driver.service.eq_ignore_ascii_case(FOR_HID));
    let found = state(devices, &driver_of).0;
    let all = portals(devices).into_iter().all(|id| usable(&driver_of(id)));
    if all && matches!(found, State::NeedsGettingReady | State::NotAllReady) {
        State::Ready
    } else {
        found
    }
}

fn told((state, can): (State, Option<Can>)) -> RealPortal {
    let (short, text) = match state {
        State::NotPluggedIn => (
            "Not plugged in",
            "Plug in a portal for PlayStation, Wii or Wii U to play with your real figures.".to_string(),
        ),
        State::NeedsGettingReady => (
            "Not ready for every game",
            "Spyro's Adventure and Giants on the PS3 should work with it as it is. For any other Skylanders game, \
                 Omoio can switch it to a driver that comes with Windows. Only the driver on this PC changes. The portal \
                 itself doesn't, so it goes on working on your console. Other programs on this PC may not find it until you put Windows' driver back. Windows asks for permission first, and \
                 says the publisher is unknown, because Omoio isn't code signed yet."
                .to_string(),
        ),
        State::Ready => (
            "Ready",
            "Choose My own portal under Portal in the settings of each game you want to play with it. Unplug it to \
                 use Omoio's portal menu."
                .to_string(),
        ),
        State::NotAllReady => (
            "More than one portal is plugged in",
            "One is ready and another isn't. Leave in only the one you play with.".to_string(),
        ),
        State::Replug => (
            "Unplug it and plug it in again",
            "Windows isn't done with its driver. If this is still here after you plug it in again, restart the PC."
                .to_string(),
        ),
        State::WrongKind => (
            "This portal won't work",
            "It is one for Xbox, or the one sold for PC and Mac with the first game, and Omoio can't make it ready. \
             Games need a portal for PlayStation, Wii or Wii U."
                .to_string(),
        ),
        State::GameRuns => ("Not checked", "Omoio looks for your portal when no game is running.".to_string()),
    };
    let more = match (state, can) {
        (State::Ready, Some(Can::PutBack)) => {
            "Switch a wireless portal on first. In another USB port it has to be made ready again. It goes on working \
             on your console as it is. Other programs on this PC may not find it until you put Windows' driver back, \
             so do that before you remove Omoio."
        }
        // Another program's driver is that program's to take away.
        (State::Ready, _) => "Switch a wireless portal on first. In another USB port it has to be made ready again.",
        _ => "",
    };
    RealPortal { state, short, text, more: more.to_string(), can }
}

fn look() -> (State, Option<Can>) {
    state(&usb_devices(Which::PluggedIn), driver_of)
}

/// Off the window's thread, as Windows may be busy with the device.
#[tauri::command(async)]
pub fn real_portal(app: AppHandle) -> RealPortal {
    // A friend's game too.
    let game = app.state::<crate::session::Session>().playing().is_some() || crate::coop::visiting(&app).is_some();
    told(if game { (State::GameRuns, None) } else { look() })
}

/// Whether a portal is plugged in that an emulator would take, on whatever
/// driver.
pub fn is_plugged_in() -> bool {
    !portals(&usb_devices(Which::PluggedIn)).is_empty()
}

/// What a start has to do with a portal of the player's (own_portal.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The game is set to it.
    SetToIt,
    /// The game takes it in place of Omoio's, if it is plugged in.
    TakesIt,
    /// The game takes it, and has no portal menu to lose.
    NeedsIt,
    /// Dolphin keeps it from the game until it is chosen, and the player
    /// seems to want it.
    LeavesIt,
}

/// What to ask before a Skylanders game starts, title and words: its portal
/// isn't there, or another one is than the game would use. A game's page
/// shows the words alone. `as_it_is` is whether the game can use a portal on
/// Windows' usual driver.
pub fn start_warning(start: Start, as_it_is: bool) -> Option<(&'static str, String)> {
    let state = if as_it_is { state_as_it_is(&usb_devices(Which::PluggedIn), driver_of) } else { look().0 };
    warning(start, state)
}

fn warning(start: Start, state: State) -> Option<(&'static str, String)> {
    use Start::*;
    let (title, text) = match (start, state) {
        (SetToIt, State::NotPluggedIn) => (
            "Your portal isn't plugged in",
            "This game is set to your own portal. Plug it in first, or change Portal in this game's settings.",
        ),
        (SetToIt, State::NeedsGettingReady) => (
            "Your portal needs getting ready",
            "This game is set to your own portal, and it can't use it yet. Get it ready under Portal in this game's \
             settings first.",
        ),
        (SetToIt, State::NotAllReady) => (
            "More than one portal is plugged in",
            "This game is set to your own portal, and one of those plugged in isn't ready. Leave in only the one you \
             play with.",
        ),
        (SetToIt, State::Replug) => (
            "Your portal isn't ready",
            "This game is set to your own portal. Unplug it and plug it in again first. If that doesn't help, restart \
             the PC.",
        ),
        (SetToIt, State::WrongKind) => (
            "This portal won't work",
            "This game is set to your own portal, and the one plugged in is a kind it can't use. Plug in one for \
             PlayStation, Wii or Wii U, or change Portal in this game's settings.",
        ),
        (NeedsIt, State::NeedsGettingReady) => (
            "Your portal needs getting ready",
            "This game can't use your own portal yet. Get it ready under Portal in this game's settings first.",
        ),
        (TakesIt, State::NeedsGettingReady) => (
            "Your own portal is plugged in",
            "Your own portal is plugged in, so the portal menu won't work. Unplug it to use the menu. To play with \
             your own, get it ready and choose My own portal, both in this game's settings.",
        ),
        (LeavesIt, State::NeedsGettingReady | State::Ready | State::NotAllReady | State::Replug) => (
            "Your own portal is plugged in",
            "Your own portal is plugged in, but this game is set to Omoio's. To play with your own, choose My own \
             portal under Portal in this game's settings.",
        ),
        (TakesIt, State::Ready | State::NotAllReady | State::Replug) => (
            "Your own portal is plugged in",
            "Your own portal is plugged in, and this game takes it in place of Omoio's, so the portal menu won't work. \
             Unplug it, or choose My own portal under Portal in this game's settings.",
        ),
        _ => return None,
    };
    Some((title, text.to_string()))
}

// ---- the buttons ----

static CHANGING: AtomicBool = AtomicBool::new(false);

struct Changing;

impl Drop for Changing {
    fn drop(&mut self) {
        CHANGING.store(false, Ordering::SeqCst);
    }
}

/// Whether a driver is being changed, which unplugs the portal for a moment.
pub fn is_changing() -> bool {
    CHANGING.load(Ordering::SeqCst)
}

#[tauri::command]
pub async fn get_portal_ready(app: AppHandle) -> Result<RealPortal, String> {
    change(app, To::WinUsb).await
}

#[tauri::command]
pub async fn put_portal_back(app: AppHandle) -> Result<RealPortal, String> {
    change(app, To::Usual).await
}

async fn change(app: AppHandle, to: To) -> Result<RealPortal, String> {
    if CHANGING.swap(true, Ordering::SeqCst) {
        return Err("Omoio is already changing the portal's driver.".to_string());
    }
    let changing = Changing;
    tauri::async_runtime::spawn_blocking(move || {
        let _until_done = changing;
        if let Some(why) = crate::commands::portal_in_use(&app) {
            return Err(why);
        }
        let window = app.get_webview_window("main").and_then(|window| window.hwnd().ok()).map(|hwnd| hwnd.0 as isize);
        omoio_log::line(&format!("Portal: asking Windows for permission, {}", to.word()));
        let omoio = std::env::current_exe().map_err(|error| not_started(&error.to_string()))?;
        // The page says Windows is asking until this.
        let ending = with_permission(&omoio, to, window, || {
            let _ = app.emit("portal-switching", ());
        })?;
        let now = look();
        omoio_log::line(&format!("Portal: it ended with {ending:x?}, and the portal is now {:?}", now.0));
        let answer = outcome(to, ending, now)?;
        // Another program needs it so, and it would be asked about at every
        // start.
        if to == To::Usual {
            let _ = ask_about_portal(app, false);
        }
        Ok(answer)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn not_started(why: &str) -> String {
    omoio_log::line(&format!("Portal: Omoio couldn't be started with permission: {why}"));
    "Windows couldn't start Omoio with permission, so nothing was changed. Try again.".to_string()
}

/// Starts Omoio once more as administrator and waits for it to end. `on_yes`
/// runs in between, when Windows got its yes.
fn with_permission(omoio: &Path, to: To, window: Option<isize>, on_yes: impl FnOnce()) -> Result<Ending, String> {
    // Nobody can put another program in its place from here on, while Windows
    // asks. It is the player's own file, so one put there before is not seen.
    // DLLs beside it aren't read (build.rs).
    let _held = signed::hold(omoio).map_err(|error| not_started(&error.to_string()))?;
    let running = signed::run_elevated(omoio, to.word(), window).map_err(|why| match why {
        NotStarted::SaidNo => {
            omoio_log::line("Portal: the answer to Windows was no");
            "Windows didn't get a yes, so nothing was changed.".to_string()
        }
        NotStarted::Failed(why) => not_started(&why),
    })?;
    on_yes();
    running.ended(Duration::from_secs(180)).map(Ending::from_code).ok_or_else(|| {
        omoio_log::line("Portal: Windows hasn't finished after three minutes");
        "Windows is still working on the driver. Wait a little, then unplug the portal and plug it in again.".to_string()
    })
}

/// What the portal is now decides, and how it ended only says why it isn't
/// what was asked for.
fn outcome(to: To, ending: Ending, now: (State, Option<Can>)) -> Result<RealPortal, String> {
    let there = match to {
        To::WinUsb => now.0 == State::Ready,
        // Or beside one on another program's driver, which is left alone.
        To::Usual => matches!(now, (State::NeedsGettingReady, _) | (State::NotAllReady, None)),
    };
    if there {
        return Ok(told(now));
    }
    if now.0 == State::NotPluggedIn {
        let text = "The portal was unplugged. Plug it in and try again.".to_string();
        return Ok(RealPortal { text, ..told(now) });
    }
    match ending {
        Ending::Done | Ending::Replug => {
            Ok(told((State::Replug, now.1.filter(|&can| can == Can::PutBack))))
        }
        Ending::Stopped(_, error) if error == ERROR_DEVICE_INSTALL_BLOCKED.0 => Err(
            "This PC's administrator doesn't allow changes to drivers, so nothing was changed. Ask them to allow it."
                .to_string(),
        ),
        _ => Err(
            "Windows couldn't change the portal's driver. Unplug the portal, plug it in again, and try once more. If \
             it still doesn't work, Omoio's log on the Logs page says where it stopped."
                .to_string(),
        ),
    }
}

/// Whether Omoio asks to get a portal ready when it finds one that isn't.
#[tauri::command]
pub fn ask_about_portal(app: AppHandle, ask: bool) -> Result<(), String> {
    crate::core::settings::Settings::edit(&crate::commands::settings_path(&app)?, |settings| settings.ask_about_portal = ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = r"USB\VID_1430&PID_0150\5&2D5A6E&0&3";

    fn names(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    fn driver(service: &str, inf: &str, runs: bool) -> Driver {
        Driver { service: service.to_string(), inf: inf.to_string(), runs }
    }

    fn with(ids: &[&str], service: &str, inf: &str, runs: bool) -> (State, Option<Can>) {
        state(&names(ids), |_| driver(service, inf, runs))
    }

    #[test]
    fn only_a_device_with_exactly_the_portals_ids_is_one() {
        let devices = names(&[
            r"USB\ROOT_HUB30\4&1",
            r"usb\vid_1430&pid_0150\6&1",
            r"USB\VID_1430&PID_0150&MI_00\7&1",
            r"USB\VID_1430&PID_01500\7&1",
            r"USB\VID_1430&PID_4734\7&1",
            r"USB\VID_1430&PID_1F17\7&1",
            r"USB\VID_054C&PID_0150\7&1",
            r"HID\VID_1430&PID_0150\7&1",
            r"USB\VID_1430&PID_0150",
            HERE,
        ]);
        assert_eq!(portals(&devices), [&devices[1], &devices[9]]);
        assert!(!starts_with("USB\\VID_1430&PID_015å\\1", PORTAL), "cut in the middle of a letter");
    }

    #[test]
    fn a_portal_is_told_from_the_link_windows_gives() {
        let usb = |ids: &str| format!(r"\\?\USB#{ids}#5&2d5a6e&0&3#{{a5dcbf10-6530-11d2-901f-00c04fb951ed}}");
        assert!(portal_in(&usb("VID_1430&PID_0150")).unwrap().eq_ignore_ascii_case(HERE));
        assert!(portal_in(&usb("vid_1430&pid_1f17")).is_some(), "an Xbox 360's");
        for other in [&usb("VID_1430&PID_4734"), &usb("VID_054C&PID_0150"), "", r"\\?\USB", r"USB#VID_1430&PID_0150#5#{a}"] {
            assert_eq!(portal_in(other), None, "{other}");
        }
    }

    #[test]
    fn one_plugging_in_is_told_once_and_after_windows_is_done() {
        let told_of = |heard: &[bool], looks: usize| {
            let (tells, hears) = channel();
            for &plugged_in in heard {
                tells.send(Heard { id: HERE.to_string(), plugged_in }).unwrap();
            }
            drop(tells);
            let (left, told) = (std::cell::Cell::new(looks), std::cell::RefCell::new(Vec::new()));
            pass_on(
                &hears,
                |_| {
                    let done = left.get() == 0;
                    left.set(left.get().saturating_sub(1));
                    done
                },
                |plugged_in| told.borrow_mut().push((plugged_in, left.get())),
            );
            told.into_inner()
        };
        assert_eq!(told_of(&[true], 2), [(true, 0)]);
        assert_eq!(told_of(&[false], 0), [(false, 0)]);
        assert_eq!(told_of(&[false, true], 0), [(true, 0)], "out and in again at once is one plugging in");
        assert_eq!(told_of(&[true, false], 0), [(true, 0)]);
        // As a change of driver has it.
        assert_eq!(told_of(&[false, false], 0), [(false, 0)]);
        assert!(told_of(&[], 0).is_empty());
    }

    #[test]
    fn windows_takes_the_request_to_say_so() {
        let (listening, hears) = listen().unwrap();
        drop(listening);
        assert!(hears.recv().is_err(), "nothing calls once it is let go of");
    }

    #[test]
    fn each_driver_gives_its_state() {
        assert_eq!(with(&[], "", "", false), (State::NotPluggedIn, None));
        assert_eq!(with(&[HERE], "HidUsb", "input.inf", true), (State::NeedsGettingReady, Some(Can::GetReady)));
        assert_eq!(with(&[HERE], "", "", false), (State::NeedsGettingReady, Some(Can::GetReady)));
        // Windows' own writes the name in capitals.
        assert_eq!(with(&[HERE], "WINUSB", "winusb.inf", true), (State::Ready, Some(Can::PutBack)));
        assert_eq!(with(&[HERE], "WINUSB", "winusb.inf", false), (State::Replug, Some(Can::PutBack)));
        assert_eq!(with(&[HERE], "WinUSB", "oem12.inf", true), (State::Ready, None), "the player's own, from Zadig");
        assert_eq!(with(&[HERE], "libusbK", "oem12.inf", true), (State::Ready, None));
    }

    #[test]
    fn a_portal_on_windows_usual_driver_is_ready_for_a_game_that_takes_it_so() {
        let as_it_is = |ids: &[&str], service: &str, runs| state_as_it_is(&names(ids), |_| driver(service, "input.inf", runs));
        assert_eq!(as_it_is(&[HERE], "HidUsb", true), State::Ready);
        assert_eq!(as_it_is(&[HERE], "WinUSB", true), State::Ready);
        assert_eq!(as_it_is(&[HERE], "HidUsb", false), State::NeedsGettingReady, "it doesn't run");
        assert_eq!(as_it_is(&[HERE], "", true), State::NeedsGettingReady, "no driver at all");
        assert_eq!(as_it_is(&[], "HidUsb", true), State::NotPluggedIn);
        assert_eq!(as_it_is(&[r"USB\VID_1430&PID_1F17\5&1"], "HidUsb", true), State::WrongKind);
        let second = r"USB\VID_1430&PID_0150\5&9";
        let one_of_each = |id: &str| driver(if id == HERE { "WinUSB" } else { "HidUsb" }, "", true);
        assert_eq!(state_as_it_is(&names(&[HERE, second]), one_of_each), State::Ready);
        // And then nothing is said about getting it ready.
        assert_eq!(warning(Start::SetToIt, State::Ready), None);
        assert!(!warning(Start::TakesIt, State::Ready).unwrap().1.contains("ready"));
    }

    #[test]
    fn a_portal_no_emulator_knows_is_said_to_be_one_only_when_it_is_alone() {
        let xbox = r"USB\VID_1430&PID_1F17\5&1";
        assert_eq!(with(&[xbox], "", "", false), (State::WrongKind, None));
        assert_eq!(with(&[r"USB\VID_1430&PID_09AB\5&1"], "", "", false), (State::WrongKind, None));
        assert_eq!(with(&[xbox, HERE], "WINUSB", "winusb.inf", true).0, State::Ready);
        assert_eq!(with(&[r"USB\VID_1430&PID_4734\5&1"], "", "", false).0, State::NotPluggedIn, "a guitar");
    }

    #[test]
    fn two_portals_are_ready_when_both_are_and_one_can_be_put_back() {
        let second = r"USB\VID_1430&PID_0150\5&9";
        let beside = |first: Driver| {
            state(&names(&[HERE, second]), |id| if id == HERE { first.clone() } else { driver("HidUsb", "input.inf", true) })
        };
        assert_eq!(beside(driver("WINUSB", "winusb.inf", true)), (State::NotAllReady, Some(Can::PutBack)));
        assert_eq!(beside(driver("WinUSB", "oem12.inf", true)), (State::NotAllReady, None));
        assert_eq!(beside(driver("HidUsb", "input.inf", true)), (State::NeedsGettingReady, Some(Can::GetReady)));
        assert_eq!(with(&[HERE, second], "WINUSB", "winusb.inf", true), (State::Ready, Some(Can::PutBack)));
    }

    #[test]
    fn the_copy_with_permission_knows_two_words_and_nothing_else() {
        assert_eq!(To::asked(&names(&["--portal-get-ready"])), Some(To::WinUsb));
        assert_eq!(To::asked(&names(&["--portal-usual-driver"])), Some(To::Usual));
        for other in [
            &[][..],
            &["--portal-get-ready", HERE],
            &["--play", "--portal-get-ready"],
            &["--Portal-get-ready"],
            &["--portal-get-ready "],
        ] {
            assert_eq!(To::asked(&names(other)), None, "{other:?}");
        }
    }

    #[test]
    fn how_it_ended_comes_back_from_the_exit_code() {
        for ending in [
            Ending::Done,
            Ending::Replug,
            Ending::Stopped(Step::FindingThePortal, 0),
            Ending::Stopped(Step::Installing, 5),
            Ending::Stopped(Step::Installing, ERROR_DEVICE_INSTALL_BLOCKED.0),
            Ending::Stopped(Step::Checking, 0),
            // A crash.
            Ending::Unknown(0xC000_0005),
        ] {
            assert_eq!(Ending::from_code(ending.code()), ending);
        }
        let denied = windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(5));
        assert_eq!(stopped(Step::Installing)(denied), Ending::Stopped(Step::Installing, 5));
        let blocked = windows::core::Error::from_hresult(ERROR_DEVICE_INSTALL_BLOCKED.to_hresult());
        assert_eq!(stopped(Step::Installing)(blocked), Ending::Stopped(Step::Installing, 0xE000_0248));
    }

    #[test]
    fn what_the_portal_is_now_decides_over_how_it_ended() {
        let ready = (State::Ready, Some(Can::PutBack));
        let usual = (State::NeedsGettingReady, Some(Can::GetReady));
        let gone = (State::NotPluggedIn, None);
        assert_eq!(outcome(To::WinUsb, Ending::Unknown(9), ready).unwrap().state, State::Ready);
        assert_eq!(outcome(To::Usual, Ending::Done, usual).unwrap().state, State::NeedsGettingReady);
        let waits = outcome(To::WinUsb, Ending::Replug, usual).unwrap();
        assert_eq!((waits.state, waits.can), (State::Replug, None));
        let said = |to, ending, now| outcome(to, ending, now).unwrap_err();
        let blocked = Ending::Stopped(Step::Installing, ERROR_DEVICE_INSTALL_BLOCKED.0);
        assert!(said(To::WinUsb, blocked, usual).contains("administrator"));
        assert!(said(To::WinUsb, Ending::Stopped(Step::Checking, 0), usual).contains("try once more"));
        assert!(said(To::Usual, Ending::Stopped(Step::Installing, 5), ready).contains("try once more"));
        let unplugged = outcome(To::WinUsb, Ending::Stopped(Step::Checking, 0), gone).unwrap();
        assert_eq!((unplugged.state, unplugged.text.contains("was unplugged")), (State::NotPluggedIn, true));
        let one_of_two = (State::NotAllReady, Some(Can::PutBack));
        assert!(said(To::WinUsb, Ending::Stopped(Step::Installing, 5), one_of_two).contains("try once more"));
        assert_eq!(outcome(To::Usual, Ending::Done, (State::NotAllReady, None)).unwrap().state, State::NotAllReady);
    }

    #[test]
    fn a_start_is_only_held_up_when_the_game_would_get_the_wrong_portal() {
        use State::*;
        use Start::*;
        let title = |start, state| warning(start, state).map(|(title, _)| title);
        for state in [NotPluggedIn, NeedsGettingReady, NotAllReady, Replug, WrongKind] {
            assert!(title(SetToIt, state).is_some(), "{state:?}");
        }
        assert_eq!(title(SetToIt, Ready), None);
        for state in [NeedsGettingReady, Ready, NotAllReady, Replug] {
            assert_eq!(title(TakesIt, state), Some("Your own portal is plugged in"));
            assert_eq!(title(LeavesIt, state), Some("Your own portal is plugged in"));
        }
        assert_eq!(title(NeedsIt, Ready), None, "the right one, with no menu to lose");
        assert_eq!(title(NeedsIt, NeedsGettingReady), Some("Your portal needs getting ready"));
        for start in [TakesIt, NeedsIt, LeavesIt] {
            assert_eq!(title(start, NotPluggedIn), None);
            assert_eq!(title(start, WrongKind), None);
        }
        // Else choosing it leads to a second question.
        assert!(warning(TakesIt, NeedsGettingReady).unwrap().1.contains("get it ready"));
        // The game's page leaves the title out.
        for state in [NotPluggedIn, NeedsGettingReady, Ready, NotAllReady, Replug, WrongKind] {
            let start = if state == Ready { TakesIt } else { SetToIt };
            assert!(warning(start, state).unwrap().1.contains("our own portal"), "{state:?}");
        }
    }

    #[test]
    fn what_the_player_reads() {
        use State::*;
        for state in [NotPluggedIn, NeedsGettingReady, Ready, NotAllReady, Replug, WrongKind, GameRuns] {
            let said = told((state, None));
            assert!(!said.short.is_empty() && !said.text.is_empty());
            for words in [said.short, &said.text, &said.more] {
                assert!(!words.contains(['\u{2014}', '!', '\n']) && !words.contains("  "), "{words}");
                assert!(!words.contains("Zadig") && !words.contains("WinUSB"), "{words}");
            }
        }
        // Before the yes: what Windows will ask, and what it costs.
        let asks = told((NeedsGettingReady, Some(Can::GetReady))).text;
        for words in ["Windows asks for permission", "publisher is unknown", "Other programs on this PC may not find it"] {
            assert!(asks.contains(words), "{words}");
        }
        assert!(told((Ready, Some(Can::PutBack))).more.contains("before you remove Omoio"));
        // The switch is this PC's, and nobody has to undo it for a console.
        for state in [(NeedsGettingReady, Some(Can::GetReady)), (Ready, Some(Can::PutBack))] {
            let said = told(state);
            assert!((said.text + &said.more).contains("goes on working on your console"), "{state:?}");
        }
        assert!(!told((Ready, None)).more.contains("driver"), "not Omoio's to put back");
        assert!(told((WrongKind, None)).text.contains("Xbox"));
    }

    #[test]
    fn the_page_reads_it_as_it_is_written() {
        let json = serde_json::to_value(told((State::NeedsGettingReady, Some(Can::GetReady)))).unwrap();
        assert_eq!((&json["state"], &json["can"]), (&"needs-getting-ready".into(), &"get-ready".into()));
        let json = serde_json::to_value(told((State::Ready, Some(Can::PutBack)))).unwrap();
        assert_eq!((&json["state"], &json["can"]), (&"ready".into(), &"put-back".into()));
    }

    #[test]
    fn windows_has_both_infs() {
        for inf in [WINUSB_INF, USUAL_INF] {
            assert!(Path::new(&String::from_utf16(&windows_inf(inf)).unwrap()).is_file(), "{inf}");
        }
    }

    /// OMOIO_EXE is a built Omoio, started through Windows' question as the
    /// buttons do. Changes the portal's driver and changes it back.
    #[test]
    #[ignore = "changes a driver, only for the stand-in"]
    fn with_permission_the_driver_goes_on_and_off() {
        let omoio = std::path::PathBuf::from(std::env::var_os("OMOIO_EXE").unwrap());
        for (to, state) in [(To::WinUsb, State::Ready), (To::Usual, State::NeedsGettingReady)] {
            let mut yes = false;
            let ending = with_permission(&omoio, to, None, || yes = true).unwrap();
            assert_eq!((ending, yes), (Ending::Done, true));
            assert_eq!(outcome(to, ending, look()).unwrap().state, state);
        }
    }

    /// Omoio is held while it runs, and is started again meanwhile.
    #[test]
    fn a_program_that_runs_can_be_held_and_started() {
        let this = std::env::current_exe().unwrap();
        let _held = signed::hold(&this).unwrap();
        assert!(std::process::Command::new(&this).arg("--list").output().unwrap().status.success());
    }

    /// Waits for what the lab does with the stand-in, and says each time what
    /// the page would be told and find. OMOIO_TOLD is how that should go, such
    /// as "true needs-getting-ready, false not-plugged-in".
    #[test]
    #[ignore = "needs the stand-in to be plugged in and pulled out"]
    fn plugging_in_and_pulling_out_is_told() {
        let wanted = std::env::var("OMOIO_TOLD").unwrap();
        let (_listening, hears) = listen().unwrap();
        println!("listening");
        let (tells, told_of) = channel();
        let started = std::time::Instant::now();
        std::thread::spawn(move || {
            pass_on(&hears, has_settled, |plugged_in| {
                let state = serde_json::to_value(look().0).unwrap();
                let line = format!("{plugged_in} {}", state.as_str().unwrap());
                println!("{:>6.1} s  {line}", started.elapsed().as_secs_f32());
                let _ = tells.send(line);
            })
        });
        let mut all = Vec::new();
        while let Ok(line) = told_of.recv_timeout(Duration::from_secs(45)) {
            all.push(line);
            if all.len() == wanted.split(", ").count() {
                // One too many would come right after.
                all.extend(told_of.recv_timeout(Duration::from_secs(8)));
                break;
            }
        }
        assert_eq!(all.join(", "), wanted);
    }

    /// OMOIO_PORTAL is the state it should be in, as the page reads it.
    /// Changes nothing.
    #[test]
    #[ignore = "needs a portal, or the stand-in"]
    fn the_portal_here_is_in_the_state_it_should_be() {
        let found = told(look());
        println!("{found:?}, {:?}", portals(&usb_devices(Which::Ever)).into_iter().map(|id| driver_of(id)).collect::<Vec<_>>());
        assert_eq!(serde_json::to_value(found.state).unwrap(), std::env::var("OMOIO_PORTAL").unwrap());
    }
}
