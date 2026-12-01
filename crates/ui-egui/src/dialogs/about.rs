//! Help ▸ About: the framework's hosted About dialog over the app's info and the baked credits.

use craft::behavior::IconId;
use craft::theme::TypeRole;
use craft::ui::contract::Show as _;
use craft::ui::display::Text;
use craft::ui::patterns::form_dialogs::{AboutAppTab, AboutInfo, AboutLink, AboutTab, HostedAbout};

use crate::PdfCraftApp;

const COMPANY_ABOUT_TAB: &str = "内部定制";
const COMPANY_TEAM: &str = "数字发展室";
const COMPANY_SUPPORT: &str = "Bing.Zheng1@aerofugia.com";

/// Product information and links for the company build.
fn info() -> AboutInfo {
    AboutInfo::new("沃飞翼览 PDF", "沃飞长空内部 PDF 阅读与处理工具", pdfcraft_engine::build_info::version())
        .built_with(format!("{COMPANY_TEAM} · 基于开源 PdfCraft（MIT / Apache-2.0）"))
        .links(
            pdfcraft_engine::links::LINKS
                .iter()
                .filter(|l| matches!(l.command, "help.online" | "help.github"))
                .map(|l| AboutLink::new(tl!(l.label).to_string(), l.url).icon(IconId::new(l.icon))),
        )
}

impl PdfCraftApp {
    /// Opens the About window on `tab` (Help ▸ About, `help.about`).
    pub(crate) fn open_about(&mut self, tab: AboutTab) {
        let details = AboutAppTab::new("company", COMPANY_ABOUT_TAB, |ui| {
            Text::new("内部定制开发者信息").role(TypeRole::Heading).show(ui);
            Text::new(COMPANY_TEAM).show(ui);
            Text::new(COMPANY_SUPPORT).show(ui);
            Text::new("基于开源 PdfCraft 定制，原作者版权归 ArtCraft Team 及贡献者所有。").show(ui);
            Text::new("许可证：MIT OR Apache-2.0。第三方素材与字体许可请见安装目录中的 NOTICE、LICENSE-* 和 OFL-*.txt。").show(ui);
        });
        crate::dialogs::host::open(self, HostedAbout::new(info(), crate::credits_data::credits()).app_tab(details).tab(tab));
    }

    /// Opens the link the user activated in the About window, the way the `help.*` link commands do.
    pub(crate) fn about_pass(&mut self, _ctx: &egui::Context) {
        let Some(url) = self.dialogs.get_mut::<HostedAbout>().and_then(HostedAbout::take_link) else {
            return;
        };
        self.open_url(&url);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn about_community_links_keep_their_icons_and_destinations() {
        let info = super::info();
        assert_eq!(info.links.len(), 2);
        let expected = pdfcraft_engine::links::LINKS.iter().filter(|l| matches!(l.command, "help.online" | "help.github"));
        for (shown, expected) in info.links.iter().zip(expected) {
            assert_eq!(shown.url, expected.url);
            assert_eq!(shown.icon, Some(craft::behavior::IconId::new(expected.icon)));
        }
    }
}
