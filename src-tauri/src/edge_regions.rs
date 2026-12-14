// 插件给贴边窗口上报的区域，以及「光标在哪 → 这个窗口此刻穿不穿透、要给页面派发哪些
// 悬停事件」的判定。这里不碰窗口，全是纯函数，好单测；照着结果去改窗口的是 edge_window.rs。

use serde::Serialize;
use serde_json::{json, Value};

/// A rectangle in the window's logical pixels, counted from the window's
/// top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    /// A rectangle includes its top and left edges and excludes its bottom and
    /// right ones, so two adjacent rectangles share no point and one covering
    /// the whole window ends exactly at its far edges. A rectangle with no
    /// width or no height holds nothing.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// A rectangle the page wants `pluginhover` events about. Rectangles reported
/// under one id make up a single zone.
#[derive(Debug, Clone, PartialEq)]
pub struct HoverZone {
    /// `None` for a rectangle reported without one; its events then carry a
    /// null id.
    pub id: Option<String>,
    pub rect: Rect,
}

/// What a plugin reported with `window.setRegions`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Regions {
    /// Clicks landing in any of these reach the page. Everywhere else they
    /// pass through to whatever is behind the window.
    pub interactive: Vec<Rect>,
    /// The page is told when the cursor enters or leaves these. They never
    /// keep a click from passing through.
    pub hover: Vec<HoverZone>,
}

/// Where the cursor is on the desktop, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub x: i32,
    pub y: i32,
}

/// Where an edge window's top-left corner is on the desktop, and how many
/// physical pixels one of its logical pixels covers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowFrame {
    pub x: i32,
    pub y: i32,
    pub scale: f64,
}

impl WindowFrame {
    /// `None` for a scale no window can have.
    pub fn new(x: i32, y: i32, scale: f64) -> Option<Self> {
        if scale.is_finite() && scale > 0.0 {
            Some(Self { x, y, scale })
        } else {
            None
        }
    }
}

/// How a reported hover rectangle is remembered between cursor samples.
/// Named rectangles that share an id form one zone; every anonymous rectangle
/// is its own zone, so moving between two of them still reports a leave and an
/// enter even though both events carry a null id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZoneKey {
    Named(String),
    Anonymous(usize),
}

impl ZoneKey {
    /// The id put in the event detail, if the rectangle has one.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Named(id) => Some(id),
            Self::Anonymous(_) => None,
        }
    }
}

/// What the host last established for an edge window: whether its clicks were
/// passing through, and which hover zones the page was last told the cursor
/// is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Established {
    pub click_through: bool,
    /// One entry per zone the cursor is in.
    pub inside: Vec<ZoneKey>,
}

impl Default for Established {
    fn default() -> Self {
        // An edge window comes on screen passing every click through.
        Self {
            click_through: true,
            inside: Vec::new(),
        }
    }
}

/// One `pluginhover` event.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HoverChange {
    /// The zone's id, or `None` for a rectangle reported without one.
    pub id: Option<String>,
    /// Whether the cursor is now inside the zone.
    pub inside: bool,
}

/// Decide what an edge window should do about the cursor right now.
///
/// `cursor` is where the cursor is on the desktop and `frame` where the window
/// sits on the desktop, so the cursor is first expressed in the window's own
/// logical pixels. `button_down` says whether the left mouse button is being
/// held. `established` is what the host made true last time.
///
/// Returns what should be true from now on, and the `pluginhover` events that
/// getting there implies: leaves first, then enters, each in the order the
/// zones were reported under.
pub fn resolve(
    regions: &Regions,
    cursor: Cursor,
    frame: WindowFrame,
    button_down: bool,
    established: &Established,
) -> (Established, Vec<HoverChange>) {
    let x = (f64::from(cursor.x) - f64::from(frame.x)) / frame.scale;
    let y = (f64::from(cursor.y) - f64::from(frame.y)) / frame.scale;

    let mut inside: Vec<ZoneKey> = Vec::new();
    for (index, zone) in regions.hover.iter().enumerate() {
        let key = match &zone.id {
            Some(id) => ZoneKey::Named(id.clone()),
            None => ZoneKey::Anonymous(index),
        };
        if zone.rect.contains(x, y) && !inside.contains(&key) {
            inside.push(key);
        }
    }
    let mut changes = Vec::new();
    // A zone that is no longer under the cursor is left, whether the cursor
    // moved off it or the plugin replaced or removed it.
    for key in &established.inside {
        if !inside.contains(key) {
            changes.push(HoverChange {
                id: key.id().map(str::to_string),
                inside: false,
            });
        }
    }
    for key in &inside {
        if !established.inside.contains(key) {
            changes.push(HoverChange {
                id: key.id().map(str::to_string),
                inside: true,
            });
        }
    }

    // Hover zones never keep a click: they only inform the page.
    let on_interactive = regions.interactive.iter().any(|rect| rect.contains(x, y));
    let click_through = if button_down {
        // A press that began on an interactive region can be dragged anywhere.
        // Passing clicks through midway would leave the page without the rest
        // of the drag and the release, and would cut short a drag going on in
        // a window behind this one.
        established.click_through
    } else {
        !on_interactive
    };
    (
        Established {
            click_through,
            inside,
        },
        changes,
    )
}

/// DOM event the page receives when the cursor enters or leaves a hover zone.
pub const HOVER_EVENT: &str = "pluginhover";

/// The script that delivers one hover event to a page. The id is plugin text,
/// so it goes through JSON rather than into the script as-is.
pub fn hover_script(change: &HoverChange) -> Result<String, String> {
    let detail = serde_json::to_string(change).map_err(|error| error.to_string())?;
    Ok(format!(
        "window.dispatchEvent(new CustomEvent({HOVER_EVENT:?},{{detail:{detail}}}))"
    ))
}

/// Rectangles one list may hold at most. The cursor loop walks every reported
/// rectangle about thirty times a second.
pub const MAX_REGIONS: usize = 256;
/// Characters a rectangle's `id` may have at most.
pub const MAX_ID_CHARS: usize = 128;

pub const NOT_AN_EDGE_WINDOW: &str = "window.setRegions is only available to edge windows";

/// What a `window.setRegions` call reports, or why it is refused. Only an edge
/// window may report regions: any other window already takes every click made
/// anywhere on it.
pub fn regions_for(edge_window: bool, params: Option<&Value>) -> Result<Regions, String> {
    if !edge_window {
        return Err(NOT_AN_EDGE_WINDOW.into());
    }
    parse_regions(params)
}

/// Read the regions of a `window.setRegions` call out of its `params`.
///
/// Both lists have to be there: a call means "these are all the regions now",
/// and a list left out by mistake must not silently clear the real one.
pub fn parse_regions(params: Option<&Value>) -> Result<Regions, String> {
    let params = params.ok_or("window.setRegions requires params")?;
    let Some(fields) = params.as_object() else {
        return Err("window.setRegions params must be an object".into());
    };
    let interactive = parse_list(fields.get("interactive"), "interactive")?
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let rect = parse_rect(value, "interactive", index)?;
            // Checked for uniformity; only hover zones' ids are kept.
            parse_id(value, "interactive", index)?;
            Ok(rect)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let hover = parse_list(fields.get("hover"), "hover")?
        .iter()
        .enumerate()
        .map(|(index, value)| {
            Ok(HoverZone {
                id: parse_id(value, "hover", index)?,
                rect: parse_rect(value, "hover", index)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Regions { interactive, hover })
}

/// One list of the params, with its size already bounded.
fn parse_list<'a>(list: Option<&'a Value>, name: &str) -> Result<&'a [Value], String> {
    let rects = list
        .and_then(Value::as_array)
        .ok_or_else(|| format!("window.setRegions requires {name} to be an array"))?;
    if rects.len() > MAX_REGIONS {
        return Err(format!(
            "window.setRegions accepts at most {MAX_REGIONS} rectangles in {name}"
        ));
    }
    Ok(rects)
}

/// The position and size of one reported rectangle. Every field has to be a
/// number that is not negative; zero is allowed, and leaves a rectangle that
/// holds nothing.
fn parse_rect(value: &Value, list: &str, index: usize) -> Result<Rect, String> {
    let place = format!("{list}[{index}]");
    let Some(fields) = value.as_object() else {
        return Err(format!("{place} must be an object"));
    };
    let field = |name: &str| -> Result<f64, String> {
        let number = fields
            .get(name)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("{place}.{name} must be a number"))?;
        if number < 0.0 {
            return Err(format!("{place}.{name} must not be negative"));
        }
        Ok(number)
    };
    Ok(Rect {
        x: field("x")?,
        y: field("y")?,
        width: field("width")?,
        height: field("height")?,
    })
}

/// A rectangle's `id`: left out or `null` for none, otherwise a string of at
/// most `MAX_ID_CHARS` characters.
fn parse_id(value: &Value, list: &str, index: usize) -> Result<Option<String>, String> {
    let place = format!("{list}[{index}]");
    match value.get("id") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) if id.chars().count() <= MAX_ID_CHARS => Ok(Some(id.clone())),
        Some(Value::String(_)) => Err(format!(
            "{place}.id must have at most {MAX_ID_CHARS} characters"
        )),
        Some(_) => Err(format!("{place}.id must be a string")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASED: bool = false;
    const HELD: bool = true;

    fn rect(x: impl Into<f64>, y: impl Into<f64>, width: impl Into<f64>, height: impl Into<f64>) -> Rect {
        Rect {
            x: x.into(),
            y: y.into(),
            width: width.into(),
            height: height.into(),
        }
    }

    fn zone(
        id: Option<&str>,
        x: impl Into<f64>,
        y: impl Into<f64>,
        width: impl Into<f64>,
        height: impl Into<f64>,
    ) -> HoverZone {
        HoverZone {
            id: id.map(str::to_string),
            rect: rect(x.into(), y.into(), width.into(), height.into()),
        }
    }

    /// A window at the top-left corner of the desktop, unscaled: cursor and
    /// window coordinates are the same numbers.
    fn plain() -> WindowFrame {
        WindowFrame::new(0, 0, 1.0).unwrap()
    }

    fn at(x: i32, y: i32) -> Cursor {
        Cursor { x, y }
    }

    fn zones(changes: &[HoverChange]) -> Vec<(Option<&str>, bool)> {
        changes
            .iter()
            .map(|change| (change.id.as_deref(), change.inside))
            .collect()
    }

    fn inside(id: Option<&str>) -> (Option<&str>, bool) {
        (id, true)
    }

    fn outside(id: Option<&str>) -> (Option<&str>, bool) {
        (id, false)
    }

    #[test]
    fn cursor_on_an_interactive_region_keeps_the_click_and_everywhere_else_passes_it_through() {
        // 一块 100×50 的按钮区域，光标在里外之间移动。
        let regions = Regions {
            interactive: vec![rect(20, 30, 100, 50)],
            hover: Vec::new(),
        };
        let established = Established::default();
        let (moved, _) = resolve(&regions, at(60, 50), plain(), RELEASED, &established);
        assert!(!moved.click_through);
        let (away, _) = resolve(&regions, at(15, 50), plain(), RELEASED, &moved);
        assert!(away.click_through);
        let (back, _) = resolve(&regions, at(119, 79), plain(), RELEASED, &away);
        assert!(!back.click_through);
    }

    #[test]
    fn a_region_includes_its_top_and_left_edges_and_excludes_its_bottom_and_right_ones() {
        let regions = Regions {
            interactive: vec![rect(10, 10, 20, 20)],
            hover: Vec::new(),
        };
        let established = Established::default();
        for (cursor, expected) in [
            (at(9, 15), true),
            (at(10, 15), false),
            (at(29, 29), false),
            (at(30, 15), true),
            (at(15, 10), false),
            (at(15, 30), true),
        ] {
            let (next, _) = resolve(&regions, cursor, plain(), RELEASED, &established);
            assert_eq!(next.click_through, expected, "cursor at {:?}", cursor);
        }
    }

    #[test]
    fn any_of_several_interactive_regions_keeps_the_click() {
        // 两块区域中间隔着一条空隙：空隙里仍要穿透。
        let regions = Regions {
            interactive: vec![rect(0, 0, 50, 40), rect(60, 0, 50, 40)],
            hover: Vec::new(),
        };
        let established = Established::default();
        let (first, _) = resolve(&regions, at(10, 10), plain(), RELEASED, &established);
        assert!(!first.click_through);
        let (gap, _) = resolve(&regions, at(55, 10), plain(), RELEASED, &first);
        assert!(gap.click_through);
        let (second, _) = resolve(&regions, at(100, 10), plain(), RELEASED, &gap);
        assert!(!second.click_through);
    }

    #[test]
    fn hover_zones_report_entering_and_leaving_without_keeping_clicks() {
        let regions = Regions {
            interactive: Vec::new(),
            hover: vec![zone(Some("corner"), 240, 0, 240, 14)],
        };
        let established = Established::default();
        let (entered, changes) = resolve(&regions, at(300, 5), plain(), RELEASED, &established);
        assert_eq!(zones(&changes), [inside(Some("corner"))]);
        // 悬停区域不拦截点击：光标在里面时仍然穿透。
        assert!(entered.click_through);
        let (same, changes) = resolve(&regions, at(400, 10), plain(), RELEASED, &entered);
        assert_eq!(zones(&changes), []);
        assert!(same.click_through);
        let (left, changes) = resolve(&regions, at(400, 20), plain(), RELEASED, &same);
        assert_eq!(zones(&changes), [outside(Some("corner"))]);
        assert!(left.click_through);
    }

    #[test]
    fn leaving_is_reported_before_entering() {
        // 两个左右相邻的悬停区域，光标从左边一步跨到右边。
        let regions = Regions {
            interactive: Vec::new(),
            hover: vec![
                zone(Some("left"), 0, 0, 100, 20),
                zone(Some("right"), 100, 0, 100, 20),
            ],
        };
        let established = Established::default();
        let (in_left, changes) = resolve(&regions, at(50, 5), plain(), RELEASED, &established);
        assert_eq!(zones(&changes), [inside(Some("left"))]);
        let (_, changes) = resolve(&regions, at(150, 5), plain(), RELEASED, &in_left);
        assert_eq!(
            zones(&changes),
            [outside(Some("left")), inside(Some("right"))]
        );
    }

    #[test]
    fn overlapping_zones_are_entered_in_the_order_they_were_reported() {
        let regions = Regions {
            interactive: Vec::new(),
            hover: vec![
                zone(Some("later"), 0, 0, 100, 100),
                zone(Some("earlier"), 0, 0, 200, 200),
            ],
        };
        let (established, changes) = resolve(&regions, at(50, 5), plain(), RELEASED, &Established::default());
        assert_eq!(
            zones(&changes),
            [inside(Some("later")), inside(Some("earlier"))]
        );
        assert_eq!(
            established.inside,
            [ZoneKey::Named("later".into()), ZoneKey::Named("earlier".into())]
        );
        // 离开小的那个，还留在大的那个里。
        let (_, changes) = resolve(&regions, at(150, 150), plain(), RELEASED, &established);
        assert_eq!(zones(&changes), [outside(Some("later"))]);
    }

    #[test]
    fn rectangles_sharing_an_id_are_one_zone() {
        // 一个区域由两块矩形拼成：从一块跨到另一块不算离开。
        let regions = Regions {
            interactive: Vec::new(),
            hover: vec![
                zone(Some("frame"), 0, 0, 40, 10),
                zone(Some("frame"), 0, 90, 40, 10),
            ],
        };
        let (entered, changes) = resolve(&regions, at(20, 5), plain(), RELEASED, &Established::default());
        assert_eq!(zones(&changes), [inside(Some("frame"))]);
        let (crossed, changes) = resolve(&regions, at(20, 95), plain(), RELEASED, &entered);
        assert_eq!(zones(&changes), []);
        assert_eq!(crossed.inside, [ZoneKey::Named("frame".into())]);
    }

    #[test]
    fn click_through_stays_as_it_is_while_the_mouse_button_is_held() {
        let regions = Regions {
            interactive: vec![rect(20, 30, 100, 50)],
            hover: Vec::new(),
        };
        // 按住时把光标带进区域：不切成可点击，免得抢走别的窗口正在进行的拖动。
        let established = Established::default();
        let (held, _) = resolve(&regions, at(60, 50), plain(), HELD, &established);
        assert!(held.click_through);
        // 松开以后才生效。
        let (released, _) = resolve(&regions, at(60, 50), plain(), RELEASED, &held);
        assert!(!released.click_through);
        // 在区域里按下，再拖出区域：拖完之前保持可点击，页面才收得到后面的移动和松开。
        let (dragged_out, _) = resolve(&regions, at(200, 200), plain(), HELD, &released);
        assert!(!dragged_out.click_through);
        let (released, _) = resolve(&regions, at(200, 200), plain(), RELEASED, &dragged_out);
        assert!(released.click_through);
    }

    #[test]
    fn hover_zones_still_follow_the_cursor_while_the_mouse_button_is_held() {
        let regions = Regions {
            interactive: vec![rect(0, 0, 50, 50)],
            hover: vec![zone(Some("corner"), 100, 0, 50, 50)],
        };
        let established = Established::default();
        let (held_inside, _) = resolve(&regions, at(10, 10), plain(), HELD, &established);
        assert!(held_inside.click_through);
        let (held, changes) = resolve(&regions, at(120, 10), plain(), HELD, &held_inside);
        // 按住只冻结穿透状态，悬停事件照常。
        assert!(held.click_through);
        assert_eq!(zones(&changes), [inside(Some("corner"))]);
    }

    #[test]
    fn a_hover_zone_removed_under_the_cursor_reports_leaving() {
        // 光标停在热区里时，插件把区域换成没有热区的一组：页面要收到一次离开。
        let regions = Regions {
            interactive: Vec::new(),
            hover: vec![zone(Some("corner"), 240, 0, 240, 14)],
        };
        let (entered, _) = resolve(&regions, at(300, 5), plain(), RELEASED, &Established::default());
        let replaced = Regions {
            interactive: vec![rect(0, 0, 50, 50)],
            hover: Vec::new(),
        };
        let (after, changes) = resolve(&replaced, at(300, 5), plain(), RELEASED, &entered);
        assert_eq!(zones(&changes), [outside(Some("corner"))]);
        assert!(after.inside.is_empty());
        // 反过来：光标已经停着的地方新出现一个热区，要收到一次进入。
        let (again, changes) = resolve(&regions, at(300, 5), plain(), RELEASED, &after);
        assert_eq!(zones(&changes), [inside(Some("corner"))]);
        assert_eq!(again.inside, [ZoneKey::Named("corner".into())]);
    }

    #[test]
    fn a_zone_without_an_id_is_reported_with_a_null_id() {
        let regions = Regions {
            interactive: Vec::new(),
            hover: vec![zone(None, 0, 0, 10, 10)],
        };
        let (entered, changes) = resolve(&regions, at(5, 5), plain(), RELEASED, &Established::default());
        assert_eq!(zones(&changes), [(None, true)]);
        assert_eq!(entered.inside, [ZoneKey::Anonymous(0)]);
        let (_, changes) = resolve(&regions, at(50, 5), plain(), RELEASED, &entered);
        assert_eq!(zones(&changes), [(None, false)]);
    }

    #[test]
    fn anonymous_rectangles_each_report_their_own_enter_and_leave() {
        // 两个没写 id 的相邻矩形：从左边跨到右边，仍要逐个离开、逐个进入。
        let regions = Regions {
            interactive: Vec::new(),
            hover: vec![zone(None, 0, 0, 100, 20), zone(None, 100, 0, 100, 20)],
        };
        let (in_left, changes) = resolve(
            &regions,
            at(50, 5),
            plain(),
            RELEASED,
            &Established::default(),
        );
        assert_eq!(zones(&changes), [(None, true)]);
        assert_eq!(in_left.inside, [ZoneKey::Anonymous(0)]);
        let (in_right, changes) = resolve(&regions, at(150, 5), plain(), RELEASED, &in_left);
        assert_eq!(zones(&changes), [(None, false), (None, true)]);
        assert_eq!(in_right.inside, [ZoneKey::Anonymous(1)]);
    }

    #[test]
    fn no_regions_and_empty_rectangles_pass_every_click_through() {
        let regions = Regions {
            interactive: vec![rect(10, 10, 0, 40), rect(10, 10, 40, 0)],
            hover: Vec::new(),
        };
        let (next, _) = resolve(&regions, at(20, 20), plain(), RELEASED, &Established::default());
        assert!(next.click_through);
        let (next, _) = resolve(
            &Regions::default(),
            at(20, 20),
            plain(),
            RELEASED,
            &Established::default(),
        );
        assert!(next.click_through);
    }

    #[test]
    fn cursor_coordinates_are_converted_from_desktop_pixels_to_window_logical_pixels() {
        // 150% 缩放，窗口左上角在桌面 (1000, 40)：逻辑 100..150 × 0..40 的区域
        // 占物理 150..225 × 0..60。
        let regions = Regions {
            interactive: vec![rect(100, 0, 50, 40)],
            hover: Vec::new(),
        };
        let frame = WindowFrame::new(1000, 40, 1.5).unwrap();
        let established = Established::default();
        let (inside, _) = resolve(&regions, at(1000 + 150, 40), frame, RELEASED, &established);
        assert!(!inside.click_through);
        let (before, _) = resolve(&regions, at(1000 + 149, 40), frame, RELEASED, &established);
        assert!(before.click_through);
        let (after, _) = resolve(&regions, at(1000 + 225, 40), frame, RELEASED, &established);
        assert!(after.click_through);
        let (below, _) = resolve(&regions, at(1000 + 200, 40 + 60), frame, RELEASED, &established);
        assert!(below.click_through);

        // 125% 缩放：逻辑 8..16 是物理 10..20。
        let regions = Regions {
            interactive: vec![rect(8, 8, 8, 8)],
            hover: Vec::new(),
        };
        let frame = WindowFrame::new(0, 0, 1.25).unwrap();
        let (inside, _) = resolve(&regions, at(10, 19), frame, RELEASED, &established);
        assert!(!inside.click_through);
        let (outside, _) = resolve(&regions, at(20, 19), frame, RELEASED, &established);
        assert!(outside.click_through);

        // 主显示器在负坐标区域：换算照常。
        let regions = Regions {
            interactive: vec![rect(240, 0, 240, 14)],
            hover: Vec::new(),
        };
        let frame = WindowFrame::new(-480, 0, 2.0).unwrap();
        let (inside, _) = resolve(&regions, at(-480 + 480, 27), frame, RELEASED, &established);
        assert!(!inside.click_through);
        let (outside, _) = resolve(&regions, at(-480 + 479, 27), frame, RELEASED, &established);
        assert!(outside.click_through);
    }

    #[test]
    fn window_frame_refuses_a_scale_no_window_can_have() {
        assert_eq!(WindowFrame::new(0, 0, 1.0), Some(plain()));
        assert_eq!(WindowFrame::new(0, 0, 0.0), None);
        assert_eq!(WindowFrame::new(0, 0, -1.5), None);
        assert_eq!(WindowFrame::new(0, 0, f64::NAN), None);
        assert_eq!(WindowFrame::new(0, 0, f64::INFINITY), None);
    }

    #[test]
    fn hover_events_are_dispatched_with_their_detail_as_json() {
        let script = hover_script(&HoverChange {
            id: Some("corner".into()),
            inside: true,
        })
        .unwrap();
        assert_eq!(
            script,
            r#"window.dispatchEvent(new CustomEvent("pluginhover",{detail:{"id":"corner","inside":true}}))"#
        );
        // 没写 id 的矩形派发 null id。
        assert_eq!(
            hover_script(&HoverChange {
                id: None,
                inside: false,
            })
            .unwrap(),
            r##"window.dispatchEvent(new CustomEvent("pluginhover",{detail:{"id":null,"inside":false}}))"##
        );
        // id 是插件给的文字：引号、反斜杠、换行、</script> 都只能当数据，不能改写脚本。
        assert_eq!(
            hover_script(&HoverChange {
                id: Some("a\"b\\c\n</script>;alert(1)".into()),
                inside: true,
            })
            .unwrap(),
            r##"window.dispatchEvent(new CustomEvent("pluginhover",{detail:{"id":"a\"b\\c\n</script>;alert(1)","inside":true}}))"##
        );
    }

    fn regions(params: Value) -> Result<Regions, String> {
        parse_regions(Some(&params))
    }

    #[test]
    fn regions_are_read_from_both_lists() {
        let parsed = regions(json!({
            "interactive": [
                { "id": "button", "x": 20, "y": 30.5, "width": 100, "height": 50 },
                { "x": 0, "y": 0, "width": 480, "height": 1040 }
            ],
            "hover": [
                { "id": "corner", "x": 240, "y": 0, "width": 240, "height": 14 }
            ]
        }))
        .unwrap();
        assert_eq!(
            parsed,
            Regions {
                interactive: vec![rect(20, 30.5, 100, 50), rect(0, 0, 480, 1040)],
                hover: vec![zone(Some("corner"), 240, 0, 240, 14)],
            }
        );
    }

    #[test]
    fn a_call_may_report_no_rectangle_at_all() {
        // 整体替换：两组都给空数组就是「哪都不拦截」。
        assert_eq!(regions(json!({ "interactive": [], "hover": [] })), Ok(Regions::default()));
    }

    #[test]
    fn params_have_to_be_an_object_with_both_lists() {
        let missing = |params: Option<Value>| parse_regions(params.as_ref());
        assert!(missing(None).is_err());
        assert!(missing(Some(Value::Null)).is_err());
        assert!(missing(Some(json!([]))).is_err());
        assert!(missing(Some(json!("regions"))).is_err());
        // 少写一组是错误，不能当成「清空」。
        let only = |params: Value| regions(params).unwrap_err();
        assert!(only(json!({ "interactive": [] })).contains("hover"));
        assert!(only(json!({ "hover": [] })).contains("interactive"));
        assert!(only(json!({ "interactive": {}, "hover": [] })).contains("interactive"));
        assert!(only(json!({ "interactive": [], "hover": null })).contains("hover"));
        assert!(only(json!({})).contains("interactive"));
    }

    #[test]
    fn a_rectangle_needs_four_numbers() {
        for field in ["x", "y", "width", "height"] {
            let mut rectangle = json!({ "x": 1, "y": 2, "width": 30, "height": 40 });
            rectangle.as_object_mut().unwrap().remove(field);
            let error = regions(json!({ "interactive": [rectangle], "hover": [] })).unwrap_err();
            assert!(error.contains(&format!("interactive[0].{field}")), "{error}");
        }
        for value in [
            json!({ "x": 1, "y": 2, "width": null, "height": 40 }),
            json!({ "x": 1, "y": 2, "width": "30", "height": 40 }),
            json!({ "x": 1, "y": 2, "width": true, "height": 40 }),
            json!({ "x": 1, "y": 2, "width": [30], "height": 40 }),
            json!({ "x": 1, "y": 2, "width": { "value": 30 }, "height": 40 }),
        ] {
            let error = regions(json!({ "interactive": [value], "hover": [] })).unwrap_err();
            assert!(error.contains("interactive[0].width must be a number"), "{error}");
        }
        // 不是对象、不是数组的列表。
        let error = regions(json!({ "interactive": [40], "hover": [] })).unwrap_err();
        assert!(error.contains("interactive[0] must be an object"), "{error}");
        let error = regions(json!({ "interactive": { "x": 0 }, "hover": [] })).unwrap_err();
        assert!(error.contains("interactive"), "{error}");
        // 错误信息指向出事的那一组、那一个矩形、缺的那个字段。
        let error = regions(json!({
            "interactive": [],
            "hover": [{ "id": "a", "x": 0, "y": 0, "width": 10, "height": 10 }, { "x": 0, "y": 0, "height": 10 }]
        }))
        .unwrap_err();
        assert!(error.contains("hover[1].width must be a number"), "{error}");
    }

    #[test]
    fn a_rectangle_rejects_negative_numbers_but_takes_zero() {
        for field in ["x", "y", "width", "height"] {
            let mut rectangle = json!({ "x": 1, "y": 2, "width": 30, "height": 40 });
            rectangle[field] = json!(-1);
            let error = regions(json!({ "interactive": [rectangle], "hover": [] })).unwrap_err();
            assert!(
                error.contains(&format!("interactive[0].{field} must not be negative")),
                "{error}"
            );
        }
        let parsed = regions(json!({
            "interactive": [{ "x": 0, "y": 0, "width": 0, "height": 0 }],
            "hover": []
        }))
        .unwrap();
        assert_eq!(parsed.interactive, [rect(0, 0, 0, 0)]);
    }

    #[test]
    fn ids_are_optional_short_strings() {
        let parsed = regions(json!({
            "interactive": [{ "x": 0, "y": 0, "width": 10, "height": 10 }],
            "hover": [
                { "x": 0, "y": 0, "width": 10, "height": 10 },
                { "id": null, "x": 0, "y": 0, "width": 10, "height": 10 },
                { "id": "", "x": 0, "y": 0, "width": 10, "height": 10 }
            ]
        }))
        .unwrap();
        assert_eq!(parsed.hover[0].id, None);
        assert_eq!(parsed.hover[1].id, None);
        assert_eq!(parsed.hover[2].id, Some(String::new()));
        for bad_id in [json!(7), json!(true), json!(["corner"])] {
            let error = regions(json!({
                "interactive": [],
                "hover": [{ "id": bad_id, "x": 0, "y": 0, "width": 10, "height": 10 }]
            }))
            .unwrap_err();
            assert!(error.contains("hover[0].id must be a string"), "{error}");
        }
        // 两组里的 id 都要校验；上限正好 128 个字符。
        let long = "x".repeat(MAX_ID_CHARS + 1);
        let too_long = json!({
            "interactive": [{ "id": long, "x": 0, "y": 0, "width": 10, "height": 10 }],
            "hover": [{ "id": long, "x": 0, "y": 0, "width": 10, "height": 10 }]
        });
        assert!(
            regions(too_long.clone())
                .unwrap_err()
                .contains("interactive[0].id must have at most"),
        );
        let mut only_hover_too_long = json!({ "interactive": [], "hover": [] });
        only_hover_too_long["hover"] = too_long["hover"].clone();
        assert!(
            regions(only_hover_too_long)
                .unwrap_err()
                .contains("hover[0].id must have at most"),
        );
        let fits = "x".repeat(MAX_ID_CHARS);
        let error = regions(json!({
            "interactive": [{ "id": fits, "x": 0, "y": 0, "width": 10, "height": 10 }],
            "hover": [{ "id": fits, "x": 0, "y": 0, "width": 10, "height": 10 }]
        }));
        assert!(error.is_ok());
    }

    #[test]
    fn too_many_rectangles_are_rejected() {
        let rectangle = json!({ "x": 0, "y": 0, "width": 1, "height": 1 });
        let mut fits = vec![rectangle.clone(); MAX_REGIONS];
        assert!(regions(json!({ "interactive": fits, "hover": [] })).is_ok());
        fits.push(rectangle);
        for list in ["interactive", "hover"] {
            let mut params = json!({ "interactive": [], "hover": [] });
            params[list] = json!(fits);
            let error = regions(params).unwrap_err();
            assert!(
                error.contains(&format!("at most {MAX_REGIONS} rectangles in {list}")),
                "{error}"
            );
        }
    }

    #[test]
    fn only_edge_windows_may_report_regions() {
        let valid = json!({ "interactive": [], "hover": [] });
        // 普通窗口、弹出窗口调用：参数合法也拒绝。
        let error = regions_for(false, Some(&valid)).unwrap_err();
        assert!(error.contains("only available to edge windows"), "{error}");
        // 贴边窗口调用：参数不合法照样拒绝，并说明哪里不对。
        let error = regions_for(true, Some(&json!({ "interactive": [] }))).unwrap_err();
        assert!(error.contains("hover"), "{error}");
        assert_eq!(regions_for(true, Some(&valid)), Ok(Regions::default()));
        // 报错里带着方法名，插件好定位。
        assert!(regions_for(true, None).unwrap_err().contains("window.setRegions"));
    }
}
