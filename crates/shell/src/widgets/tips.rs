use bk::date::CivilDate;

use super::listing::Listing;
use crate::localize::tr;

const TIPS: u32 = 8;

pub(super) fn listing() -> Listing {
    let CivilDate { month, day, .. } = CivilDate::today();
    let tip = (31 * month + day) % TIPS;
    Listing {
        heading: tr!("widget-tip-title", tip = tip),
        body: tr!("widget-tip", tip = tip),
        ..Listing::default()
    }
}
