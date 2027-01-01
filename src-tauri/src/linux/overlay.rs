//! A game keeps its own window on Linux for now: Omoio doesn't look for it,
//! place it or know whether it is in front. The functions are those of
//! backends/rpcs3/overlay.rs, for a game without a window.

pub fn find_window(_pid: u32, _is_game: &dyn Fn(&str) -> bool) -> Option<isize> {
    None
}

pub fn has_game_window(_pid: u32, _is_game: &dyn Fn(&str) -> bool) -> bool {
    false
}

pub fn attach(_game: isize, _host: isize) {}

pub fn keep(_game: isize, _host: isize) {}

pub fn keep_over(_game: isize, _host: isize) -> bool {
    false
}

pub fn exists(_game: isize) -> bool {
    false
}

pub fn put_behind(_window: isize, _front: isize) {}

pub fn can_be_covered(_front: isize, _game: Option<isize>) -> bool {
    false
}

pub fn ours_has_focus(_game: isize, _host: isize) -> bool {
    false
}

pub fn hide(_game: isize) {}

pub fn show(_game: isize, _activate: bool) {}

pub fn focus(_game: isize) {}

pub fn bring_to_front(_window: isize) -> bool {
    false
}

pub fn mouse_down() -> bool {
    false
}

pub fn front() -> isize {
    0
}

pub fn process_of(_window: isize) -> u32 {
    0
}

pub fn has_owner(_window: isize) -> bool {
    false
}

pub fn enabled(_window: isize) -> bool {
    false
}

pub fn off_screen(_window: isize) -> bool {
    false
}

pub fn front_belongs_to(_processes: &[u32]) -> bool {
    false
}

pub fn place(_game: isize, _x: i32, _y: i32, _width: i32, _height: i32) {}
