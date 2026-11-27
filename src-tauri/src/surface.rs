// Geometry stays in physical desktop coordinates; the webview receives logical offsets.
use std::sync::Mutex;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SurfaceMode {
    #[default]
    Pet,
    Menu,
    Settings,
    Panel,
}

impl SurfaceMode {
    pub fn parse(mode: &str) -> Result<Self, String> {
        match mode {
            "pet" => Ok(Self::Pet),
            "menu" => Ok(Self::Menu),
            "settings" => Ok(Self::Settings),
            "panel" => Ok(Self::Panel),
            _ => Err("mode must be pet, menu, settings or panel".into()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Pet => "pet",
            Self::Menu => "menu",
            Self::Settings => "settings",
            Self::Panel => "panel",
        }
    }

    // 展开的透明区域会挡住下面桌面的点击，所以每种状态只取刚好放得下的尺寸。
    // `extra_rows` 是插件贡献的行数：菜单每行 40px，设置每行 54px，
    // 插件加行时浮层跟着变高，不会被裁掉。
    fn logical_size(self, extra_rows: usize) -> (f64, f64) {
        let extra_rows = extra_rows.min(MAX_EXTRA_ROWS) as f64;
        match self {
            Self::Pet => (128.0, 128.0),
            // 菜单 200×240 上限，左右各留 12px 给阴影，另留桌宠和摆位间距。
            Self::Menu => (224.0, 424.0 + MENU_ROW_HEIGHT * extra_rows),
            // 设置窗口 320×292，左右各留 12px 给阴影，另留贴桌宠的间距。
            Self::Settings => (344.0, 488.0 + SETTINGS_ROW_HEIGHT * extra_rows),
            Self::Panel => (420.0, 620.0),
        }
    }
}

/// 一行插件贡献的菜单项高度，与前端 `popupLayout.ts` 的每行 40px 一致。
pub const MENU_ROW_HEIGHT: f64 = 40.0;
/// 一行插件贡献的设置项高度（46px 行 + 8px 上边距），与前端 `.pet-settings__model-row` 一致。
pub const SETTINGS_ROW_HEIGHT: f64 = 54.0;
/// 贡献行数上限，防止清单声明过多行把窗口撑到离谱的尺寸。
const MAX_EXTRA_ROWS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Default)]
pub struct PetSurface {
    pub mode: SurfaceMode,
    // This is never replaced with the expanded window's top-left corner.
    pub compact: Option<PhysicalBounds>,
    /// 拖动开始时窗口和紧凑宠物的位置。展开状态下拖动的是整个放大窗口，
    /// 紧凑位置按同样的位移跟着走，收起时宠物就落在拖到的位置。
    pub drag: Option<DragAnchor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DragAnchor {
    pub window_x: i32,
    pub window_y: i32,
    pub compact: PhysicalBounds,
}

impl DragAnchor {
    /// 窗口移动到 (x, y) 时，紧凑宠物应在的位置。
    pub fn compact_at(&self, x: i32, y: i32) -> PhysicalBounds {
        let dx = i64::from(x) - i64::from(self.window_x);
        let dy = i64::from(y) - i64::from(self.window_y);
        let shift = |origin: i32, delta: i64| {
            (i64::from(origin) + delta).clamp(i32::MIN as i64, i32::MAX as i64) as i32
        };
        PhysicalBounds {
            x: shift(self.compact.x, dx),
            y: shift(self.compact.y, dy),
            ..self.compact
        }
    }
}

#[derive(Default)]
pub struct PetSurfaceState(pub Mutex<PetSurface>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceLayout {
    pub mode: &'static str,
    pub width: f64,
    pub height: f64,
    pub pet_x: f64,
    pub pet_y: f64,
}

#[derive(Debug, Clone)]
pub struct SurfacePlacement {
    pub x: i32,
    pub y: i32,
    pub layout: SurfaceLayout,
}

fn clamp_axis(origin: i64, size: u32, area_origin: i32, area_size: u32) -> i32 {
    let low = i64::from(area_origin);
    let high = low + i64::from(area_size.saturating_sub(size));
    origin
        .clamp(low, high)
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

pub fn clamp_compact(mut pet: PhysicalBounds, area: PhysicalBounds) -> PhysicalBounds {
    pet.x = clamp_axis(i64::from(pet.x), pet.width, area.x, area.width);
    pet.y = clamp_axis(i64::from(pet.y), pet.height, area.y, area.height);
    pet
}

pub fn placement(
    mode: SurfaceMode,
    pet: PhysicalBounds,
    scale: f64,
    work_area: PhysicalBounds,
    extra_rows: usize,
) -> SurfacePlacement {
    let (width, height) = mode.logical_size(extra_rows);
    if mode == SurfaceMode::Pet {
        // Do not clamp on collapse: restore the exact saved compact origin.
        return SurfacePlacement {
            x: pet.x,
            y: pet.y,
            layout: SurfaceLayout {
                mode: mode.name(),
                width,
                height,
                pet_x: 0.0,
                pet_y: 0.0,
            },
        };
    }
    let physical_width = ((width * scale).round() as u32).min(work_area.width.max(1));
    let physical_height = ((height * scale).round() as u32).min(work_area.height.max(1));
    // Prefer a bottom-right dock. At the left/top edges, move the surface into
    // the work area and return an offset so the pet itself does not move.
    let x = clamp_axis(
        i64::from(pet.x) + i64::from(pet.width) - i64::from(physical_width),
        physical_width,
        work_area.x,
        work_area.width,
    );
    let space_above = i64::from(pet.y) - i64::from(work_area.y);
    let expansion = i64::from(physical_height.saturating_sub(pet.height));
    let menu_fits_below = i64::from(pet.y) + i64::from(physical_height)
        <= i64::from(work_area.y) + i64::from(work_area.height);
    let y_origin = if mode == SurfaceMode::Menu && space_above < expansion && menu_fits_below {
        i64::from(pet.y)
    } else {
        i64::from(pet.y) - expansion
    };
    let y = clamp_axis(y_origin, physical_height, work_area.y, work_area.height);
    SurfacePlacement {
        x,
        y,
        layout: SurfaceLayout {
            mode: mode.name(),
            width: f64::from(physical_width) / scale,
            height: f64::from(physical_height) / scale,
            pet_x: (f64::from(pet.x) - f64::from(x)) / scale,
            pet_y: (f64::from(pet.y) - f64::from(y)) / scale,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> PhysicalBounds {
        PhysicalBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        }
    }

    #[test]
    fn modes_are_exact_and_bounded() {
        for invalid in ["", "PET", " panel", "panel ", "window", "../pet"] {
            assert!(SurfaceMode::parse(invalid).is_err());
        }
        for valid in ["pet", "menu", "settings", "panel"] {
            assert!(SurfaceMode::parse(valid).is_ok());
        }
    }

    #[test]
    fn expanded_drag_moves_compact_anchor_by_same_delta() {
        let compact = PhysicalBounds {
            x: 900,
            y: 600,
            width: 192,
            height: 192,
        };
        let anchor = DragAnchor {
            window_x: 800,
            window_y: 210,
            compact,
        };
        let moved = anchor.compact_at(650, 300);
        assert_eq!((moved.x, moved.y), (750, 690));
        assert_eq!((moved.width, moved.height), (192, 192));
        // 原地不动时紧凑位置不变
        assert_eq!(anchor.compact_at(800, 210), compact);
        // 极端坐标不溢出
        let far = DragAnchor {
            window_x: i32::MIN,
            window_y: 0,
            compact,
        }
        .compact_at(i32::MAX, 0);
        assert_eq!(far.x, i32::MAX);
    }

    #[test]
    fn anchor_round_trip_at_multiple_dpi_and_all_edges() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let size = (128.0_f64 * scale).round() as u32;
            for (x, y) in [
                (0, 0),
                (20, 30),
                (600, 400),
                (1920 - size as i32, 1040 - size as i32),
            ] {
                let pet = PhysicalBounds {
                    x,
                    y,
                    width: size,
                    height: size,
                };
                for mode in [
                    SurfaceMode::Menu,
                    SurfaceMode::Settings,
                    SurfaceMode::Panel,
                    SurfaceMode::Menu,
                ] {
                    let p = placement(mode, pet, scale, area(), 0);
                    assert!((f64::from(p.x) + p.layout.pet_x * scale - f64::from(x)).abs() < 0.001);
                    assert!((f64::from(p.y) + p.layout.pet_y * scale - f64::from(y)).abs() < 0.001);
                    assert!(p.x >= 0 && p.y >= 0);
                    assert!(f64::from(p.x) + p.layout.width * scale <= 1920.001);
                    assert!(f64::from(p.y) + p.layout.height * scale <= 1040.001);
                }
                let collapsed = placement(SurfaceMode::Pet, pet, scale, area(), 0);
                assert_eq!((collapsed.x, collapsed.y), (x, y));
                assert_eq!(
                    (collapsed.layout.width, collapsed.layout.height),
                    (128.0, 128.0)
                );
            }
        }
    }

    #[test]
    fn small_negative_coordinate_monitor_preserves_anchor() {
        let area = PhysicalBounds {
            x: -800,
            y: -600,
            width: 400,
            height: 350,
        };
        let pet = PhysicalBounds {
            x: -780,
            y: -590,
            width: 192,
            height: 192,
        };
        let p = placement(SurfaceMode::Panel, pet, 1.5, area, 0);
        assert_eq!((p.x, p.y), (-800, -600));
        assert_eq!(
            (p.layout.width * 1.5, p.layout.height * 1.5),
            (400.0, 350.0)
        );
        assert_eq!(p.layout.pet_x * 1.5, 20.0);
        assert_eq!(p.layout.pet_y * 1.5, 10.0);
        let collapsed = placement(SurfaceMode::Pet, pet, 1.5, area, 0);
        assert_eq!((collapsed.x, collapsed.y), (pet.x, pet.y));
    }

    #[test]
    fn menu_at_top_keeps_room_for_all_three_items() {
        let pet = PhysicalBounds {
            x: 810,
            y: 140,
            width: 192,
            height: 192,
        };
        let p = placement(SurfaceMode::Menu, pet, 1.5, area(), 0);
        assert_eq!(p.y, pet.y);
        assert_eq!(p.layout.pet_y, 0.0);
        assert!(p.layout.height - 128.0 - 24.0 >= 132.0);
    }

    #[test]
    fn disconnected_monitor_position_is_recovered_on_startup() {
        let pet = PhysicalBounds {
            x: -3000,
            y: 2000,
            width: 128,
            height: 128,
        };
        let clamped = clamp_compact(pet, area());
        assert_eq!((clamped.x, clamped.y), (0, 912));
    }

    #[test]
    fn contributed_rows_grow_menu_and_settings_but_not_pet_or_panel() {
        // 不加行：尺寸与改动前完全一致。
        assert_eq!(SurfaceMode::Menu.logical_size(0), (224.0, 424.0));
        assert_eq!(SurfaceMode::Settings.logical_size(0), (344.0, 488.0));
        assert_eq!(SurfaceMode::Pet.logical_size(0), (128.0, 128.0));
        assert_eq!(SurfaceMode::Panel.logical_size(0), (420.0, 620.0));
        // 每行：菜单 +40，设置 +54；宽度不变。
        assert_eq!(SurfaceMode::Menu.logical_size(3), (224.0, 424.0 + 120.0));
        assert_eq!(SurfaceMode::Settings.logical_size(2), (344.0, 488.0 + 108.0));
        // 桌宠与面板不受影响。
        assert_eq!(SurfaceMode::Pet.logical_size(5), (128.0, 128.0));
        assert_eq!(SurfaceMode::Panel.logical_size(5), (420.0, 620.0));
        // 行数有上限，清单声明再多也不会把窗口无限撑高。
        assert_eq!(
            SurfaceMode::Menu.logical_size(1000),
            SurfaceMode::Menu.logical_size(100)
        );
        // 撑得再高也不超过屏幕工作区。
        let pet = PhysicalBounds {
            x: 900,
            y: 600,
            width: 192,
            height: 192,
        };
        let p = placement(SurfaceMode::Menu, pet, 1.5, area(), 1000);
        assert!(f64::from(p.y) + p.layout.height * 1.5 <= 1040.001);
    }
}
