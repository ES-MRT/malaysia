use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;

use super::piece;
use crate::effects::{app_id, with_text};
use crate::protocols::focus::follows_focus;
use crate::protocols::gtk_shell::{free_edges, is_gtk};
use crate::windows::frame::Window;
use crate::workspaces::full_screen::{is_browser, set_tiled};

const STYLED_FIREFOXES: [&str; 4] = [
    "firefox",
    "firefox-esr",
    "firefox-devedition",
    "firefox-nightly",
];

#[derive(Clone, Copy, PartialEq)]
enum HiddenBy {
    MalaysiasBar,
    ServerSideFrame,
    TiledEdges,
    Nothing,
}

fn hidden_by(window: &Window, firefox_styled: bool) -> HiddenBy {
    let surface = window.toplevel().unwrap().wl_surface();
    let styled = || {
        firefox_styled
            && with_text(surface, app_id, |id| STYLED_FIREFOXES.contains(&id)) == Some(true)
    };
    match window {
        _ if !window.draws_own_bar() => HiddenBy::MalaysiasBar,
        _ if is_browser(window) && !styled() => HiddenBy::Nothing,
        _ if is_gtk(surface) || is_browser(window) => HiddenBy::TiledEdges,
        _ if follows_focus(surface) => HiddenBy::ServerSideFrame,
        _ => HiddenBy::Nothing,
    }
}

pub struct Dress {
    pub bare: bool,
    pub buttons: bool,
    pub firefox_styled: bool,
}

pub fn dress(window: &Window, with: Dress) -> bool {
    let hidden_by = hidden_by(window, with.firefox_styled);
    let piece = piece(window);
    let tabbed = piece.tabs.borrow().is_some();
    let changed =
        (piece.bare.replace(with.bare), piece.tabbed.replace(tabbed)) != (with.bare, tabbed);
    let keeps_its_own = tabbed && hidden_by == HiddenBy::Nothing;
    piece.plain.set(!with.buttons || keeps_its_own);
    let merged = !with.buttons || tabbed;
    let edges = match hidden_by {
        HiddenBy::MalaysiasBar => piece.arranged.get(),
        _ => merged,
    };
    changed
        | tile_edges(window, edges)
        | serve(window, merged && hidden_by == HiddenBy::ServerSideFrame)
}

pub fn undress(window: &Window) {
    tile_edges(window, false);
    undress_in_full_screen(window);
}

pub fn undress_in_full_screen(window: &Window) -> bool {
    piece(window).bare.set(false);
    piece(window).tabbed.set(false);
    piece(window).plain.set(false);
    if piece(window).edged.replace(false) {
        free_edges(window.toplevel().unwrap().wl_surface());
    }
    serve(window, false)
}

pub fn served(window: &Window) -> bool {
    piece(window).served.get()
}

fn tile_edges(window: &Window, tiled: bool) -> bool {
    piece(window).edged.set(tiled);
    let toplevel = window.toplevel().unwrap();
    let changed = toplevel.with_pending_state(|state| set_tiled(&mut state.states, tiled));
    if changed && !tiled {
        free_edges(toplevel.wl_surface());
    }
    changed
}

fn serve(window: &Window, serve: bool) -> bool {
    let changed = piece(window).served.replace(serve) != serve;
    if changed {
        let mode = match serve {
            true => Mode::ServerSide,
            false => Mode::ClientSide,
        };
        let toplevel = window.toplevel().unwrap();
        toplevel.with_pending_state(|state| state.decoration_mode = Some(mode));
    }
    changed
}
