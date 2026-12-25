use super::Dashboard;
use gpui_kit::component::{StyledExt, button::{Button, ButtonVariants}};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use hp_charge_limit_desktop::i18n::{self, Language, tr};

impl Dashboard {
    pub(super) fn language_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().v_flex().gap_2()
            .child(tr("Language"))
            .child(div().h_flex().gap_2()
                .children([
                    ("language-en", "English", Language::English),
                    ("language-zh-tw", "繁體中文", Language::TraditionalChinese),
                ].map(|(id, label, selected)| {
                    Button::new(id).outline().label(label)
                        .when(i18n::language() == selected, |button| button.primary())
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if let Err(error) = i18n::set_language(selected) {
                                view.notice = Some((true, error));
                            }
                            cx.notify();
                        }))
                })))
    }
}
