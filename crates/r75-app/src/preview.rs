//! 无窗口预览：用 GDI+ 离屏渲染各页面为 PNG（`Rainy75V2Driver.exe --preview <目录>`）。
//! 预览与真实界面使用同一个 `Ui::paint` 与同一套演示数据。

use std::ffi::c_void;
use std::fs;
use std::path::Path;

use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HDC, HGDIOBJ,
};

use crate::gfx::{self, Canvas};
use crate::ui::{Page, Ui};

const LOGICAL_W: f32 = 1240.0;
const LOGICAL_H: f32 = 820.0;
const PREVIEW_SCALE: f32 = 2.0;

pub fn render_previews(dir: &Path) -> Result<(), String> {
    gfx::init();
    fs::create_dir_all(dir).map_err(|e| format!("创建目录失败：{e}"))?;

    let pw = (LOGICAL_W * PREVIEW_SCALE) as i32;
    let ph = (LOGICAL_H * PREVIEW_SCALE) as i32;
    let stride = ((pw * 3 + 3) / 4) * 4;

    let mut manifest_items = Vec::new();
    unsafe {
        let mem: HDC = CreateCompatibleDC(None);
        if mem.0.is_null() {
            return Err("CreateCompatibleDC 失败".into());
        }
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: pw,
            biHeight: -ph,
            biPlanes: 1,
            biBitCount: 24,
            biCompression: BI_RGB.0,
            biSizeImage: (stride * ph) as u32,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| format!("CreateDIBSection 失败：{e}"))?;
        if bits.is_null() {
            return Err("CreateDIBSection 返回空指针".into());
        }
        let old = SelectObject(mem, HGDIOBJ(bmp.0));

        // (文件 id, 标题, 页面, 变体)
        let screens: [(&str, &str, Page, u8); 21] = [
            ("keymap", "按键映射 · 第 1 层", Page::Keymap, 0),
            ("keymap-layer3", "按键映射 · 第 3 层（改完即写入）", Page::Keymap, 1),
            ("keymap-search", "按键映射 · 键值搜索", Page::Keymap, 10),
            ("lighting", "灯效 · 固件灯效 34 种", Page::Lighting, 9),
            ("lighting-base", "灯效 · 逐键底色（层 1）", Page::Lighting, 3),
            ("lighting-stack", "灯效 · 三层效果叠加", Page::Lighting, 4),
            ("lighting-audio", "灯效 · 音乐律动（拍点 + 横向音浪）", Page::Lighting, 19),
            ("lighting-theme", "灯效 · 预设主题「星环」", Page::Lighting, 18),
            ("lighting-phase", "灯效 · 同效果错拍（相位 + 平移）", Page::Lighting, 20),
            ("macro", "宏 · 动作编辑与录制", Page::Macro, 6),
            ("advanced", "高级键 · SOCD / TGL / 覆盖", Page::Advanced, 5),
            ("workshop-empty", "工坊 · 模块位空着（出厂状态）", Page::Workshop, 12),
            ("workshop-knob", "工坊 · 旋钮模块三个动作", Page::Workshop, 13),
            ("workshop-screen", "工坊 · IPS 屏幕 4 个素材槽", Page::Workshop, 14),
            ("workshop-rec", "工坊 · 屏幕/窗口录成 GIF", Page::Workshop, 15),
            ("workshop-matrix", "工坊 · 矩阵屏（固件已识别）", Page::Workshop, 16),
            ("workshop-detect", "工坊 · 手选与固件识别冲突", Page::Workshop, 17),
            ("settings", "键盘设置（USB 有线）", Page::Settings, 0),
            ("settings-bottom", "键盘设置 · 维护 / 固件 / 关于", Page::Settings, 11),
            ("settings-mac", "键盘设置 · 2.4G + macOS + Win 锁", Page::Settings, 8),
            ("sidebar-mini", "侧栏收起 · 只剩图标 + 悬停页名", Page::Keymap, 21),
        ];
        let mut result = Ok(());
        for (i, (id, title, page, variant)) in screens.iter().enumerate() {
            let buf = std::slice::from_raw_parts_mut(bits as *mut u8, (stride * ph) as usize);
            buf.fill(0xF8);

            let mut ui = Ui::demo();
            ui.setup_preview(*page, *variant);
            if let Some(c) = Canvas::new(mem, PREVIEW_SCALE) {
                ui.paint(&c, LOGICAL_W, LOGICAL_H);
            } else {
                result = Err("GDI+ Canvas 创建失败".into());
                break;
            }

            let mut rgb = vec![0u8; (pw * ph * 3) as usize];
            for row in 0..ph as usize {
                let src = &buf[row * stride as usize..row * stride as usize + (pw * 3) as usize];
                let dst = &mut rgb[row * (pw * 3) as usize..(row + 1) * (pw * 3) as usize];
                for x in 0..pw as usize {
                    dst[x * 3] = src[x * 3 + 2];
                    dst[x * 3 + 1] = src[x * 3 + 1];
                    dst[x * 3 + 2] = src[x * 3];
                }
            }
            let file = format!("{:02}-{}.png", i + 1, id);
            if let Err(e) = write_png(&dir.join(&file), pw as u32, ph as u32, &rgb) {
                result = Err(e);
                break;
            }
            manifest_items.push(format!("    {{\"id\": \"{id}\", \"title\": \"{title}\", \"file\": \"{file}\"}}"));
        }

        let _ = SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        result?;
    }

    let manifest = format!(
        "{{\n  \"app\": \"雨 75 V2 驱动\",\n  \"version\": \"{}\",\n  \"width\": {},\n  \"height\": {},\n  \"scale\": {},\n  \"screens\": [\n{}\n  ]\n}}\n",
        env!("CARGO_PKG_VERSION"),
        LOGICAL_W as u32,
        LOGICAL_H as u32,
        PREVIEW_SCALE,
        manifest_items.join(",\n")
    );
    fs::write(dir.join("manifest.json"), manifest).map_err(|e| format!("写入 manifest 失败：{e}"))?;
    Ok(())
}

fn write_png(path: &Path, w: u32, h: u32, rgb: &[u8]) -> Result<(), String> {
    let file = fs::File::create(path).map_err(|e| format!("创建 {} 失败：{e}", path.display()))?;
    let wtr = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(wtr, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgb).map_err(|e| e.to_string())?;
    Ok(())
}
