// 桌面伙伴 P0 入口。全部业务与窗口逻辑在库中，main 只负责启动。
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    desktop_companion_lib::run();
}
