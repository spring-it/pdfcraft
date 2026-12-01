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
    let h = harness(|_| {});
    let welcome = h.get_by_label("欢迎使用 沃飞翼览 PDF").rect();
    let online = h.get_by_label("立即访问在线版 ↗").rect();
    assert!(online.center().x > welcome.center().x, "the online entry is on the right");
    h.get_by_label("Open file");
    assert!(h.query_by_label("Join the ArtCraft community").is_none());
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
