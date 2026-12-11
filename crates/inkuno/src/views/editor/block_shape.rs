//! The shape of the filled blocks drawn by `paint`: the corners a line rounds, and the span of the box a line
//! fills inside its block (the callout's box, the code and quote fills).

use super::*;

/// The corners a line of a block rounds: the top ones if it starts the block, the bottom ones if it ends it.
pub(super) fn corners(radius: Pixels, row: &Row) -> Corners<Pixels> {
    corners_of(radius, row.head, row.foot)
}

/// `corners` for a line that starts (`head`) or ends (`foot`) its block.
pub(super) fn corners_of(radius: Pixels, head: bool, foot: bool) -> Corners<Pixels> {
    let (top, bottom) = (
        if head { radius } else { px(0.) },
        if foot { radius } else { px(0.) },
    );
    Corners {
        top_left: top,
        top_right: top,
        bottom_right: bottom,
        bottom_left: bottom,
    }
}

/// A callout's box: the block gap above its label stays outside it, so the room of the box (`room`) is
/// its padding; the box runs to the bottom of the last line's room.
pub(super) fn callout_span(row: &Row, top: Pixels, room: Pixels) -> (Pixels, Pixels) {
    let gap = if row.head {
        (row.pad - room).max(px(0.))
    } else {
        px(0.)
    };
    (top + gap, row.height - gap)
}

/// Where a line of a filled block is drawn, from the top of the line and for its height: the first and last
/// lines stay `clear` of their edge, so that two blocks one after the other do not touch.
pub(super) fn shape_span(row: &Row, top: Pixels, clear: Pixels) -> (Pixels, Pixels) {
    let (above, below) = (
        if row.head { clear } else { px(0.) },
        if row.foot { clear } else { px(0.) },
    );
    (top + above, row.height - above - below)
}
