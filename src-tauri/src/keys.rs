//! Keys as shared code names them: Windows' virtual key numbers.
//!
//! On Windows these are the `windows` crate's own. Linux has a type of the
//! same shape with the same numbers, and the two maps from them: to the X11
//! keysym, for sending a key to a window, and to the kernel's evdev code, for
//! reading the keyboard.

#[cfg(windows)]
pub use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod linux {
    #[allow(non_camel_case_types)]
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
    pub struct VIRTUAL_KEY(pub u16);

    /// The key's name, its number, its X11 keysym (keysymdef.h) and its evdev
    /// code (input-event-codes.h), 0 where there is none.
    macro_rules! keys {
        ($($name:ident = $vk:literal, $keysym:literal, $code:literal;)*) => {
            $(pub const $name: VIRTUAL_KEY = VIRTUAL_KEY($vk);)*
            const TABLE: &[(u16, u32, u16)] = &[$(($vk, $keysym, $code)),*];
        };
    }

    keys! {
        VK_LBUTTON = 0x01, 0, 0x110;
        VK_RBUTTON = 0x02, 0, 0x111;
        VK_BACK = 0x08, 0xff08, 14;
        VK_TAB = 0x09, 0xff09, 15;
        VK_RETURN = 0x0D, 0xff0d, 28;
        VK_SHIFT = 0x10, 0xffe1, 42;
        VK_CONTROL = 0x11, 0xffe3, 29;
        VK_MENU = 0x12, 0xffe9, 56;
        VK_PAUSE = 0x13, 0xff13, 119;
        VK_CAPITAL = 0x14, 0xffe5, 58;
        VK_ESCAPE = 0x1B, 0xff1b, 1;
        VK_SPACE = 0x20, 0x0020, 57;
        VK_PRIOR = 0x21, 0xff55, 104;
        VK_NEXT = 0x22, 0xff56, 109;
        VK_END = 0x23, 0xff57, 107;
        VK_HOME = 0x24, 0xff50, 102;
        VK_LEFT = 0x25, 0xff51, 105;
        VK_UP = 0x26, 0xff52, 103;
        VK_RIGHT = 0x27, 0xff53, 106;
        VK_DOWN = 0x28, 0xff54, 108;
        VK_INSERT = 0x2D, 0xff63, 110;
        VK_DELETE = 0x2E, 0xffff, 111;
        VK_0 = 0x30, 0x30, 11;
        VK_1 = 0x31, 0x31, 2;
        VK_2 = 0x32, 0x32, 3;
        VK_3 = 0x33, 0x33, 4;
        VK_4 = 0x34, 0x34, 5;
        VK_5 = 0x35, 0x35, 6;
        VK_6 = 0x36, 0x36, 7;
        VK_7 = 0x37, 0x37, 8;
        VK_8 = 0x38, 0x38, 9;
        VK_9 = 0x39, 0x39, 10;
        VK_A = 0x41, 0x61, 30;
        VK_B = 0x42, 0x62, 48;
        VK_C = 0x43, 0x63, 46;
        VK_D = 0x44, 0x64, 32;
        VK_E = 0x45, 0x65, 18;
        VK_F = 0x46, 0x66, 33;
        VK_G = 0x47, 0x67, 34;
        VK_H = 0x48, 0x68, 35;
        VK_I = 0x49, 0x69, 23;
        VK_J = 0x4A, 0x6a, 36;
        VK_K = 0x4B, 0x6b, 37;
        VK_L = 0x4C, 0x6c, 38;
        VK_M = 0x4D, 0x6d, 50;
        VK_N = 0x4E, 0x6e, 49;
        VK_O = 0x4F, 0x6f, 24;
        VK_P = 0x50, 0x70, 25;
        VK_Q = 0x51, 0x71, 16;
        VK_R = 0x52, 0x72, 19;
        VK_S = 0x53, 0x73, 31;
        VK_T = 0x54, 0x74, 20;
        VK_U = 0x55, 0x75, 22;
        VK_V = 0x56, 0x76, 47;
        VK_W = 0x57, 0x77, 17;
        VK_X = 0x58, 0x78, 45;
        VK_Y = 0x59, 0x79, 21;
        VK_Z = 0x5A, 0x7a, 44;
        VK_LWIN = 0x5B, 0xffeb, 125;
        VK_RWIN = 0x5C, 0xffec, 126;
        VK_NUMPAD0 = 0x60, 0xffb0, 82;
        VK_NUMPAD1 = 0x61, 0xffb1, 79;
        VK_NUMPAD2 = 0x62, 0xffb2, 80;
        VK_NUMPAD3 = 0x63, 0xffb3, 81;
        VK_NUMPAD4 = 0x64, 0xffb4, 75;
        VK_NUMPAD5 = 0x65, 0xffb5, 76;
        VK_NUMPAD6 = 0x66, 0xffb6, 77;
        VK_NUMPAD7 = 0x67, 0xffb7, 71;
        VK_NUMPAD8 = 0x68, 0xffb8, 72;
        VK_NUMPAD9 = 0x69, 0xffb9, 73;
        VK_MULTIPLY = 0x6A, 0xffaa, 55;
        VK_ADD = 0x6B, 0xffab, 78;
        VK_SUBTRACT = 0x6D, 0xffad, 74;
        VK_DECIMAL = 0x6E, 0xffae, 83;
        VK_DIVIDE = 0x6F, 0xffaf, 98;
        VK_F1 = 0x70, 0xffbe, 59;
        VK_F2 = 0x71, 0xffbf, 60;
        VK_F3 = 0x72, 0xffc0, 61;
        VK_F4 = 0x73, 0xffc1, 62;
        VK_F5 = 0x74, 0xffc2, 63;
        VK_F6 = 0x75, 0xffc3, 64;
        VK_F7 = 0x76, 0xffc4, 65;
        VK_F8 = 0x77, 0xffc5, 66;
        VK_F9 = 0x78, 0xffc6, 67;
        VK_F10 = 0x79, 0xffc7, 68;
        VK_F11 = 0x7A, 0xffc8, 87;
        VK_F12 = 0x7B, 0xffc9, 88;
        VK_F13 = 0x7C, 0xffca, 183;
        VK_F14 = 0x7D, 0xffcb, 184;
        VK_F15 = 0x7E, 0xffcc, 185;
        VK_F16 = 0x7F, 0xffcd, 186;
        VK_F17 = 0x80, 0xffce, 187;
        VK_F18 = 0x81, 0xffcf, 188;
        VK_F19 = 0x82, 0xffd0, 189;
        VK_F20 = 0x83, 0xffd1, 190;
        VK_F21 = 0x84, 0xffd2, 191;
        VK_F22 = 0x85, 0xffd3, 192;
        VK_F23 = 0x86, 0xffd4, 193;
        VK_F24 = 0x87, 0xffd5, 194;
        VK_LSHIFT = 0xA0, 0xffe1, 42;
        VK_RSHIFT = 0xA1, 0xffe2, 54;
        VK_LCONTROL = 0xA2, 0xffe3, 29;
        VK_RCONTROL = 0xA3, 0xffe4, 97;
        VK_LMENU = 0xA4, 0xffe9, 56;
        VK_RMENU = 0xA5, 0xffea, 100;
        VK_OEM_1 = 0xBA, 0x3b, 39;
        VK_OEM_PLUS = 0xBB, 0x3d, 13;
        VK_OEM_COMMA = 0xBC, 0x2c, 51;
        VK_OEM_MINUS = 0xBD, 0x2d, 12;
        VK_OEM_PERIOD = 0xBE, 0x2e, 52;
        VK_OEM_2 = 0xBF, 0x2f, 53;
        VK_OEM_3 = 0xC0, 0x60, 41;
        VK_OEM_4 = 0xDB, 0x5b, 26;
        VK_OEM_5 = 0xDC, 0x5c, 43;
        VK_OEM_6 = 0xDD, 0x5d, 27;
        VK_OEM_7 = 0xDE, 0x27, 40;
        VK_OEM_8 = 0xDF, 0, 0;
        VK_OEM_102 = 0xE2, 0x3c, 86;
    }

    /// The keysym of a key, on the US layout for the keys whose place decides.
    pub fn keysym(key: VIRTUAL_KEY) -> Option<u32> {
        TABLE.iter().find(|row| row.0 == key.0 && row.1 != 0).map(|row| row.1)
    }

    /// The evdev code of a key. evdev names a key by its place.
    pub fn evdev_code(key: VIRTUAL_KEY) -> Option<u16> {
        TABLE.iter().find(|row| row.0 == key.0 && row.2 != 0).map(|row| row.2)
    }

    /// The key an evdev code stands for. A code two names share, as the left
    /// Shift's, gives the first of them.
    pub fn from_evdev(code: u16) -> Option<VIRTUAL_KEY> {
        TABLE.iter().find(|row| row.2 == code && code != 0).map(|row| VIRTUAL_KEY(row.0))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_key_has_the_same_number_as_on_windows_and_both_linux_names() {
        assert_eq!(VK_F11.0, 0x7A);
        assert_eq!((keysym(VK_F11), evdev_code(VK_F11)), (Some(0xffc8), Some(87)));
        assert_eq!(from_evdev(1), Some(VK_ESCAPE));
        assert_eq!(keysym(VK_LBUTTON), None);
    }
}
