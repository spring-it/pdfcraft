//! Community links: the About dialog shows the credits, and the home screen's community card
//! closes for the run.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;

fn harness(setup: impl FnOnce(&mut PdfCraftApp) + 'static) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            setup(&mut app);
            app
        }
    });
    h.run_steps(4);
    h
}

#[test]
fn home_keeps_the_company_welcome_and_online_entry() {
    let mut h = harness(|_| {});
    let welcome = h.get_by_label("欢迎使用 沃飞翼览 PDF").rect();
    let version = format!("(v{})", pdfcraft_engine::build_info::version());
    let badge = h.get_by_label(&version).rect();
    let online = h.get_by_label("在线版沃飞翼览 PDF").rect();
    let open = h.get_by_label("Open file").rect();
    assert!(badge.left() >= welcome.right() - 2.0 && badge.top() < welcome.bottom(), "the version belongs beside the title");
    assert!(online.left() > welcome.right() && online.top() < open.bottom(), "the online card is in the same header, on the right");
    assert!(open.width() >= 150.0 && open.height() >= 42.0, "the main Open button has a large target");
    h.get_by_label("无需安装，点击后使用默认浏览器打开");
    h.get_by_label("沃飞翼览 PDF 支持本地离线处理，默认不上传文档，不需要账号。");
    h.get_by_label("立即访问在线版 ↗");
    assert!(h.query_by_label("Join the ArtCraft community").is_none());

    h.set_size(egui::vec2(780.0, 900.0));
    h.run_steps(8);
    let open = h.get_by_label("Open file").rect();
    let link = h.get_by_label("立即访问在线版 ↗").rect();
    assert!(link.top() >= open.bottom(), "at narrower widths the online card goes below Open");
    assert!(link.right() <= 780.0, "the online action is not clipped");
}

#[test]
fn chinese_home_localizes_the_frameworks_folder_and_recent_controls() {
    let h = harness(|app| app.set_option(&egui::Context::default(), "language", "zh-hans").unwrap());
    for label in ["打开…", "打开文件", "固定文件夹…", "固定经常打开的文件夹。", "在沃飞翼览 PDF 中打开的文件会显示在这里"]
    {
        h.get_by_label(label);
    }
    let sort = h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "排序");
    assert_eq!(sort.value().as_deref(), Some("最近打开"));
}

#[test]
fn home_applies_chinese_ui_fonts_even_after_translating_in_logic() {
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "language", "zh-hans").unwrap());
    let ctx = h.ctx.clone();
    let family = craft::ui::fonts::FontRef::proportional();
    let chinese = pdfcraft_ui_egui::i18n::Lang::from_code("zh-hans").unwrap();
    let expected = pdfcraft_ui_egui::fonts::ui_fonts(chinese).stack();
    let actual = |needle: &str| ctx.fonts(|fonts| fonts.definitions().families[&egui::FontFamily::Proportional].iter().any(|name| name == needle));
    let local_han = "PdfCraft-System-Han";
    assert_eq!(actual(local_han), expected.chain(&family).iter().any(|name| name == local_han));
    h.state_mut().set_option(&ctx, "language", "en").unwrap();
    h.run_steps(6);
    h.get_by_label("Open file");
    assert!(!actual(local_han), "switching back should remove the system Chinese interface override");
}

#[test]
fn the_company_home_buttons_open_the_browser_and_a_pdf() {
    use craft::host::{Picked, ScriptedFiles};
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("home-picked.pdf");
    std::fs::write(&path, include_bytes!("../data/form.pdf")).unwrap();
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![path])]));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::app_with_files(files);
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app
    });
    h.run_steps(8);
    assert!(crate::support::step_collecting_urls(&mut h, 1).is_empty(), "Home itself never opens an external link");
    h.get_by_label("立即访问在线版 ↗").click();
    assert_eq!(crate::support::step_collecting_urls(&mut h, 4), [pdfcraft_engine::links::ONLINE]);
    h.get_by_label("Open file").click();
    crate::support::wait_until(&mut h, "a PDF opened from Home", |app| app.active_ids().is_some());
    let (_, id) = h.state().active_ids().unwrap();
    assert_eq!(h.state().session.get(id).unwrap().name, "home-picked.pdf");
}

/// Runs frames until the node labelled `label` exists and has stopped moving, then returns it. A table row is named by
/// its first cell, so a name may be the row's and its cell's: the first (outer) node is the one returned.
///
/// The About dialog is a modal centred on its own size, and switching tabs changes that size, so
/// for a few frames afterwards the modal grows and recentres and every control in it moves. A
/// fixed number of frames is a guess at how long that takes: it was too few after the 0.5.0
/// contributors refresh (78 names instead of 5) on some machines, the click on Table landed where
/// the button had been, and the table never opened (#671).
fn settled<'a>(h: &'a mut Harness<'static, PdfCraftApp>, label: &'a str) -> egui_kittest::Node<'a> {
    let mut last = None;
    for _ in 0..60 {
        h.run_steps(1);
        let now = h.query_all_by_label(label).next().map(|n| n.rect());
        if now.is_some() && now == last {
            return h.query_all_by_label(label).next().expect("the node was just found");
        }
        last = now;
    }
    panic!("{label:?} never appeared or never stopped moving");
}

#[test]
fn help_about_keeps_company_developer_and_support_information() {
    let mut h = harness(|_| {});
    crate::support::fire_menu(&mut h, "help.about");
    settled(&mut h, "数字发展室 · 基于开源 PdfCraft（MIT / Apache-2.0）");
    settled(&mut h, "内部定制").click();
    settled(&mut h, "内部定制开发者信息");
    h.get_by_label("数字发展室");
    h.get_by_label("Bing.Zheng1@aerofugia.com");
    h.get_by_label("基于开源 PdfCraft 定制，原作者版权归 ArtCraft Team 及贡献者所有。");
    h.get_by_label("许可证：MIT OR Apache-2.0。第三方素材与字体许可请见安装目录中的 NOTICE、LICENSE-* 和 OFL-*.txt。");
}

#[test]
fn about_dialog_has_contributors_and_models_tabs() {
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "dialog", "about").unwrap());
    settled(&mut h, "Contributors").click();
    // The owner is always in the compiled-in credits (contributors/contributors.json), shown by username.
    settled(&mut h, "@echelon");
    settled(&mut h, "Table").click();
    settled(&mut h, "PRs");
    settled(&mut h, "Display name").click();
    settled(&mut h, "Brandon Thomas");
    settled(&mut h, "Models").click();
    h.run_steps(4);
    assert!(h.query_all_by_label("Anthropic").count() >= 1);
}
