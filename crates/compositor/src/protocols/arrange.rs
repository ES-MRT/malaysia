use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, WEnum};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use limitless::server::arrange::limitless_arrange_v1::limitless_arrange_v1::{
    self, Layout, LimitlessArrangeV1,
};

use crate::protocols::sibling;
use crate::state::State;
use crate::windows::tile_drag::FREE;
use crate::windows::tiling::{BOTTOM_TOP, LEFT_RIGHT, QUARTERS, RIGHT_LEFT, TOP_BOTTOM, Tile};
use crate::workspaces::desktops::Direction;

pub const VERSION: u32 = 1;

pub struct Arrange;

struct Granted(bool);

impl GlobalDispatch2<LimitlessArrangeV1, State> for Arrange {
    fn bind(
        &self,
        _state: &mut State,
        _handle: &DisplayHandle,
        client: &Client,
        resource: New<LimitlessArrangeV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let granted = sibling::runs_sibling(client, "malaysia-shell");
        data_init.init(resource, Granted(granted));
    }
}

impl Dispatch2<LimitlessArrangeV1, State> for Granted {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &LimitlessArrangeV1,
        request: limitless_arrange_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        if self.0
            && let limitless_arrange_v1::Request::Arrange {
                layout: WEnum::Value(layout),
            } = request
        {
            state.arrange(layout);
        }
    }
}

impl State {
    pub(crate) fn arrange(&mut self, layout: Layout) {
        let tile = match layout {
            Layout::FullScreenLeft => return self.request_split(Direction::Left),
            Layout::FullScreenRight => return self.request_split(Direction::Right),
            _ if !FREE.contains(&self.layout_on(&self.active_output())) => {
                return self.move_beside(layout);
            }
            Layout::Fill => Tile::Fill,
            Layout::Center => Tile::Center,
            Layout::Left => Tile::Left,
            Layout::Right => Tile::Right,
            Layout::Top => Tile::Top,
            Layout::Bottom => Tile::Bottom,
            Layout::TopLeft => Tile::TopLeft,
            Layout::TopRight => Tile::TopRight,
            Layout::BottomLeft => Tile::BottomLeft,
            Layout::BottomRight => Tile::BottomRight,
            Layout::LeftRight => return self.tile_together(LEFT_RIGHT),
            Layout::RightLeft => return self.tile_together(RIGHT_LEFT),
            Layout::TopBottom => return self.tile_together(TOP_BOTTOM),
            Layout::BottomTop => return self.tile_together(BOTTOM_TOP),
            Layout::Quarters => return self.tile_together(QUARTERS),
            Layout::Restore => return self.restore_tiled(),
            Layout::Zoom => return self.toggle_fill(),
            _ => return,
        };
        self.tile(tile);
    }
}
