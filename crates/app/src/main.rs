mod assets;
#[cfg(target_os = "macos")]
mod macos_window;
mod state;
mod theme;
mod ui;

use crate::state::{ViewportMode, WorkbenchView};
use crate::theme::Palette;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

gpui_kit::actions!(
    workbench,
    [
        Quit,
        OpenAbout,
        OpenGeminiBridge,
        SendToGeminiApp,
        ToggleSidebar,
        ToggleDiff,
        ToggleMatrix,
        ToggleDashboard,
        NewSession,
        NewEphemeralSession,
        CloseSession,
        PrevSession,
        NextSession,
        DismissModal,
        ConfirmModal,
        ActivateModalAction,
        ModalNextAction,
        ModalPrevAction
    ]
);

impl Render for WorkbenchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 懒初始化新建会话与重命名输入框（支持原生 macOS 中文 IME）
        if self.new_session_name_input.is_none() {
            let inp = cx.new(|cx| {
                InputState::new(window, cx).placeholder("会话名称（留空则按首条提问自动命名）")
            });
            self.new_session_name_input = Some(inp);
        }
        if self.rename_input.is_none() {
            let inp = cx.new(|cx| InputState::new(window, cx).placeholder("输入新的会话名称"));
            cx.subscribe(&inp, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.confirm_rename_session(cx);
                }
            })
            .detach();
            self.rename_input = Some(inp);
        }
        if self.pending_clear_new_session_name
            && let Some(ref inp) = self.new_session_name_input
        {
            self.pending_clear_new_session_name = false;
            inp.update(cx, |s, cx| s.set_value("", window, cx));
        }
        if let Some(prefill) = self.pending_rename_prefill.take()
            && let Some(ref inp) = self.rename_input
        {
            inp.update(cx, |s, cx| s.set_value(prefill, window, cx));
            let fh = inp.read(cx).focus_handle(cx);
            window.focus(&fh, cx);
        }

        let modal_open = self.agent_picker_target.is_some()
            || self.promote_session_id.is_some()
            || self.confirm_close_session_id.is_some()
            || self.rename_session_id.is_some()
            || self.show_about_modal
            || self.show_gemini_bridge_modal;
        if self.pending_focus_modal && modal_open {
            self.pending_focus_modal = false;
            window.focus(&self.modal_focus_handle, cx);
        }
        let is_term_mode =
            self.mode == ViewportMode::Terminal || self.mode == ViewportMode::Matrix;
        if self.pending_focus_terminal && is_term_mode && !modal_open {
            self.pending_focus_terminal = false;
            if let Some(term) = self.active_terminal() {
                let fh = term.read(cx).focus_handle(cx);
                window.focus(&fh, cx);
            }
        }

        div()
            .relative()
            .size_full()
            .bg(Palette::bg_base())
            .text_color(Palette::text_primary())
            .flex()
            .flex_col()
            .when(modal_open, |el| el.key_context("Modal"))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let any_modal = this.agent_picker_target.is_some()
                    || this.promote_session_id.is_some()
                    || this.confirm_close_session_id.is_some()
                    || this.rename_session_id.is_some()
                    || this.show_about_modal
                    || this.show_gemini_bridge_modal;
                if any_modal && event.keystroke.key == "escape" {
                    this.dismiss_modals(cx);
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &Quit, _, cx| {
                this.shutdown_all_terminals(cx);
                cx.quit();
            }))
            .on_action(cx.listener(|this, _: &OpenAbout, _, cx| {
                this.open_about_modal(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenGeminiBridge, _, cx| {
                this.toggle_gemini_bridge_modal(cx);
            }))
            .on_action(cx.listener(|this, _: &SendToGeminiApp, _, cx| {
                this.copy_context_and_open_gemini(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.toggle_sidebar(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleDiff, _, cx| {
                this.toggle_mode(ViewportMode::FilesDiff, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleMatrix, _, cx| {
                this.toggle_mode(ViewportMode::Matrix, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleDashboard, _, cx| {
                this.toggle_mode(ViewportMode::Dashboard, cx);
            }))
            .on_action(cx.listener(|this, _: &NewSession, _, cx| {
                if let Some(pid) = this
                    .active_project_id
                    .clone()
                    .or_else(|| this.projects.first().map(|p| p.id.clone()))
                {
                    this.open_agent_picker(&pid, cx);
                } else {
                    this.open_ephemeral_agent_picker(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NewEphemeralSession, _, cx| {
                this.open_ephemeral_agent_picker(cx);
            }))
            .on_action(cx.listener(|this, _: &CloseSession, _, cx| {
                if let Some(sid) = this.active_session_id.clone() {
                    this.request_close_session(&sid, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevSession, _, cx| {
                this.select_relative_session(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &NextSession, _, cx| {
                this.select_relative_session(1, cx);
            }))
            .on_action(cx.listener(|this, _: &DismissModal, _, cx| {
                this.dismiss_modals(cx);
            }))
            .on_action(cx.listener(|this, _: &ConfirmModal, _, cx| {
                if this.confirm_close_session_id.is_some() {
                    this.activate_close_confirm_action(cx);
                } else if this.show_gemini_bridge_modal {
                    this.confirm_gemini_bridge_action(cx);
                } else if this.show_about_modal {
                    this.dismiss_modals(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ActivateModalAction, _, cx| {
                if this.confirm_close_session_id.is_some() {
                    this.activate_close_confirm_action(cx);
                } else if this.show_gemini_bridge_modal {
                    this.confirm_gemini_bridge_action(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ModalNextAction, _, cx| {
                if this.confirm_close_session_id.is_some() {
                    this.cycle_close_confirm_action(1, cx);
                } else if this.show_gemini_bridge_modal {
                    this.cycle_gemini_bridge_action(1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ModalPrevAction, _, cx| {
                if this.confirm_close_session_id.is_some() {
                    this.cycle_close_confirm_action(-1, cx);
                } else if this.show_gemini_bridge_modal {
                    this.cycle_gemini_bridge_action(-1, cx);
                }
            }))
            .child(ui::titlebar::render_titlebar(self, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!self.sidebar_collapsed, |el| {
                        el.child(ui::sidebar::render_sidebar(self, cx))
                    })
                    .child(ui::workspace::render_workspace(self, cx)),
            )
            .child(self.weather_fx.clone())
            .child(self.titlebar_glow.clone())
            .when_some(ui::sidebar::render_modals(self, cx), |el, modal| {
                el.child(modal)
            })
            .when_some(ui::about::render_about_modal(self, cx), |el, modal| {
                el.child(modal)
            })
            .when_some(
                ui::gemini_bridge::render_gemini_bridge_modal(self, cx),
                |el, modal| el.child(modal),
            )
            .when_some(ui::gemini_bridge::render_toast(self), |el, toast| {
                el.child(toast)
            })
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);

            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.set_menus(vec![
                Menu::new("Agentone").items([
                    MenuItem::action("About Agentone", OpenAbout),
                    MenuItem::separator(),
                    MenuItem::action("Gemini App 联动", OpenGeminiBridge),
                    MenuItem::action("复制上下文并切换 Gemini App", SendToGeminiApp),
                    MenuItem::separator(),
                    MenuItem::action("新建临时会话", NewEphemeralSession),
                    MenuItem::separator(),
                    MenuItem::action("Quit Agentone", Quit),
                ]),
                Menu::new("Edit").items([
                    MenuItem::action("Copy", workbench_terminal::CopySelection),
                    MenuItem::action("Paste", workbench_terminal::PasteClipboard),
                ]),
                Menu::new("View").items([
                    MenuItem::action("Toggle Sidebar", ToggleSidebar),
                ]),
            ]);
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-,", OpenAbout, None),
                KeyBinding::new("cmd-g", OpenGeminiBridge, None),
                KeyBinding::new("cmd-shift-g", SendToGeminiApp, None),
                KeyBinding::new("cmd-b", ToggleSidebar, None),
                KeyBinding::new("ctrl-cmd-s", ToggleSidebar, None),
                KeyBinding::new("cmd-o", ToggleDiff, None),
                KeyBinding::new("cmd-m", ToggleMatrix, None),
                KeyBinding::new("cmd-d", ToggleDashboard, None),
                KeyBinding::new("cmd-n", NewSession, None),
                KeyBinding::new("cmd-shift-n", NewEphemeralSession, None),
                KeyBinding::new("cmd-w", CloseSession, None),
                KeyBinding::new("cmd-up", PrevSession, None),
                KeyBinding::new("cmd-[", PrevSession, None),
                KeyBinding::new("cmd-down", NextSession, None),
                KeyBinding::new("cmd-]", NextSession, None),
                KeyBinding::new("cmd-c", workbench_terminal::CopySelection, Some("Terminal")),
                KeyBinding::new("cmd-v", workbench_terminal::PasteClipboard, Some("Terminal")),
                KeyBinding::new("tab", workbench_terminal::SendTab, Some("Terminal")),
                KeyBinding::new("shift-tab", workbench_terminal::SendBackTab, Some("Terminal")),
                KeyBinding::new("escape", DismissModal, Some("Modal")),
                KeyBinding::new("enter", ConfirmModal, Some("Modal")),
                KeyBinding::new("tab", ModalNextAction, Some("ModalNav")),
                KeyBinding::new("shift-tab", ModalPrevAction, Some("ModalNav")),
                KeyBinding::new("space", ActivateModalAction, Some("ModalNav")),
            ]);

            let bounds = Bounds::centered(None, size(px(1360.), px(860.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitleBar::title_bar_options()),
                ..WindowOptions::default()
            };

            gpui_kit::open_window(options, cx, |_, cx| cx.new(WorkbenchView::new))
                .expect("failed to open Agentone workbench window");
            cx.activate(true);
        });
}
