use super::Dashboard;
use gpui_kit::component::{
    ActiveTheme, Disableable, StyledExt,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, InputState},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use hp_charge_limit_desktop::t;
use hp_charge_limit_desktop::{self as desktop, Action, Mode, ServiceStatus, WatchResult};

fn cli_process(args: &[&str]) -> Result<async_process::Command, String> {
    let mut command = async_process::Command::from(desktop::cli_command(args)?);
    command.kill_on_drop(true);
    Ok(command)
}

async fn cli_output(args: &[&str]) -> Result<Vec<u8>, String> {
    let output = cli_process(args)?
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let detail = String::from_utf8_lossy(&output.stderr);
        if detail.trim().is_empty() {
            Err(t!("cli.status", status = output.status))
        } else {
            Err(detail.trim().into())
        }
    }
}

#[cfg(target_os = "linux")]
async fn notifications() -> Result<(), String> {
    use futures_lite::StreamExt;
    use futures_lite::io::{AsyncBufReadExt, BufReader};
    use std::process::Stdio;

    let mut child = cli_process(&["notify"])?
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut lines = BufReader::new(child.stderr.take().expect("piped stderr")).lines();
    let mut last_line = None;
    while let Some(line) = lines.try_next().await.map_err(|error| error.to_string())? {
        if !line.trim().is_empty() {
            last_line = Some(line);
        }
    }
    let status = child.status().await.map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(last_line.unwrap_or_else(|| t!("tools.listener_stopped", status = status)))
    }
}

fn is_service_tool(action: Action) -> bool {
    match action {
        Action::Stop | Action::Startup(_) | Action::Uninstall => true,
        #[cfg(windows)]
        Action::Upgrade => true,
        _ => false,
    }
}

pub(super) fn is_tool(action: Action) -> bool {
    match action {
        Action::ReadMode | Action::SetMode(_) | Action::Logs => true,
        #[cfg(target_os = "linux")]
        Action::LoadDriver => true,
        _ => is_service_tool(action),
    }
}

impl Dashboard {
    pub(super) fn can_run_tool(&self, action: Action) -> bool {
        self.loaded
            && self.snapshot.cli_error.is_none()
            && self.applying.is_none()
            && match action {
                Action::Stop => self.snapshot.service_state == ServiceStatus::Running,
                Action::Startup(enabled) => self.snapshot.startup == Some(Ok(!enabled)),
                Action::Uninstall => self.snapshot.removable,
                #[cfg(windows)]
                Action::Upgrade => self.snapshot.settings.as_ref().is_some_and(Result::is_ok),
                Action::SetMode(_) => matches!(
                    self.snapshot.service_state,
                    ServiceStatus::Stopped | ServiceStatus::Missing
                ),
                _ => true,
            }
    }

    fn confirm_tool(
        &mut self,
        action: Action,
        title: &str,
        detail: &str,
        button: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_run_tool(action) {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            title,
            Some(detail),
            &[
                PromptButton::cancel(t!("action.cancel")),
                PromptButton::new(button),
            ],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(1) {
                let _ = this.update(cx, |view, cx| view.run_action(action, cx));
            }
        })
        .detach();
    }

    fn tool_button(
        &self,
        id: &'static str,
        label: String,
        action: Action,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id)
            .outline()
            .label(label)
            .disabled(!self.can_run_tool(action))
            .on_click(cx.listener(move |view, _, _, cx| view.run_action(action, cx)))
    }

    // A command can make its own card disappear, or the follow-up read can fail.
    pub(super) fn detached_tool_report(&self) -> Option<(bool, String)> {
        let (action, error, message) = self.tool_report.as_ref()?;
        let has_card = if is_service_tool(*action) {
            self.show_service_tools()
        } else {
            self.snapshot.cli_error.is_none()
        };
        if has_card
            || self
                .notice
                .as_ref()
                .is_some_and(|(e, m)| e == error && m == message)
        {
            return None;
        }
        Some((*error, message.clone()))
    }

    pub(super) fn show_service_tools(&self) -> bool {
        matches!(
            self.snapshot.service_state,
            ServiceStatus::Running | ServiceStatus::Stopped
        )
    }

    pub(super) fn service_tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let status = &self.snapshot.service_state;
        let card = div()
            .v_flex()
            .gap_3()
            .p_5()
            .rounded_xl()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("service.management")),
            );
        #[cfg(windows)]
        let card = card.when(
            self.can_run_tool(Action::Upgrade) || self.applying == Some(Action::Upgrade),
            |this| {
                this.child(self.tool_button(
                    "upgrade-service",
                    t!("service.upgrade"),
                    Action::Upgrade,
                    cx,
                ))
            },
        );
        card.when(*status == ServiceStatus::Stopped, |this| {
            this.child(
                Checkbox::new("bypass-on-next-start")
                    .label(t!("service.allow_full"))
                    .checked(self.snapshot.bypass)
                    .disabled(self.applying.is_some())
                    .on_click(cx.listener(|view, enabled, _, cx| {
                        view.run_action(Action::Bypass(*enabled), cx)
                    })),
            )
        })
        .when(*status == ServiceStatus::Running, |this| {
            this.child(self.tool_button("stop-service", t!("service.stop"), Action::Stop, cx))
        })
        .when_some(
            self.snapshot.startup.clone(),
            |this, setting| match setting {
                Ok(enabled) => this
                    .child(
                        Checkbox::new("service-startup")
                            .label(t!("service.startup"))
                            .checked(enabled)
                            .disabled(self.applying.is_some())
                            .on_click(cx.listener(|view, enabled, _, cx| {
                                view.run_action(Action::Startup(*enabled), cx)
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(t!("service.startup_hint")),
                    ),
                Err(error) => this.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(error),
                ),
            },
        )
        .when(self.snapshot.removable, |this| {
            this.child(
                Button::new("remove-service")
                    .outline()
                    .label(t!("service.remove"))
                    .disabled(!self.can_run_tool(Action::Uninstall))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.confirm_tool(
                            Action::Uninstall,
                            &t!("service.confirm_title"),
                            &t!("service.confirm_detail"),
                            &t!("service.remove"),
                            window,
                            cx,
                        )
                    })),
            )
        })
        .when(
            cfg!(target_os = "linux") && !self.snapshot.removable,
            |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(t!("service.packaged")),
                )
            },
        )
        .when_some(
            self.tool_report
                .clone()
                .filter(|(action, _, _)| is_service_tool(*action)),
            |this, (_, error, message)| this.child(Self::feedback(error, message, cx)),
        )
    }

    pub(super) fn diagnostic_tools(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let diagnostic = self
            .tool_report
            .as_ref()
            .filter(|(action, _, _)| !is_service_tool(*action));
        let card = div()
            .v_flex()
            .gap_3()
            .p_5()
            .rounded_xl()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("tools.title")),
            )
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.tool_button(
                        "read-diagnostics",
                        t!("tools.diagnose"),
                        Action::Diagnose,
                        cx,
                    ))
                    .child(self.tool_button(
                        "read-mode",
                        t!("tools.read_mode"),
                        Action::ReadMode,
                        cx,
                    ))
                    .child(self.tool_button("read-logs", t!("tools.logs"), Action::Logs, cx)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("tools.manual_hint")),
            )
            .child(
                div().h_flex().flex_wrap().gap_2().children(
                    [
                        (Mode::Auto, "manual-auto", t!("tools.auto")),
                        (Mode::Inhibit, "manual-inhibit", t!("tools.inhibit")),
                        (Mode::Hold, "manual-hold", t!("tools.hold")),
                    ]
                    .map(|(mode, id, label)| {
                        let action = Action::SetMode(mode);
                        Button::new(id)
                            .outline()
                            .label(label.clone())
                            .disabled(!self.can_run_tool(action))
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.confirm_tool(
                                    action,
                                    &label,
                                    &t!("tools.safety"),
                                    &label,
                                    window,
                                    cx,
                                )
                            }))
                    }),
                ),
            )
            .when_some(diagnostic, |this, (_, error, message)| {
                this.child(Self::feedback(*error, message.clone(), cx))
                    // On Windows the elevated CLI shows the report in its own dialog; only a placeholder reaches us.
                    .when(cfg!(not(windows)), |this| {
                        this.child(
                            Button::new("copy-diagnostics")
                                .ghost()
                                .label(t!("tools.copy"))
                                .on_click({
                                    let message = message.clone();
                                    move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            message.clone(),
                                        ))
                                    }
                                }),
                        )
                    })
            })
            .child(self.charging_check(window, cx));
        #[cfg(target_os = "linux")]
        let card = card
            .when(self.snapshot.driver_hint.is_some(), |this| {
                this.child(self.tool_button(
                    "driver-tools",
                    t!("action.driver"),
                    Action::LoadDriver,
                    cx,
                ))
            })
            .child(
                Checkbox::new("listen-notify")
                    .label(t!("tools.notifications"))
                    .checked(self.notifications.is_some())
                    .disabled(self.applying.is_some())
                    .on_click(cx.listener(|view, enabled: &bool, _, cx| {
                        view.notification_error = None;
                        view.notifications = enabled.then(|| {
                            cx.spawn(async move |this, cx| {
                                let result = notifications().await;
                                let _ = this.update(cx, |view, cx| {
                                    view.notifications = None;
                                    view.notification_error = result.err();
                                    cx.notify();
                                });
                            })
                        });
                        cx.notify();
                    })),
            )
            .when_some(self.notification_error.clone(), |this, error| {
                this.child(Self::feedback(true, error, cx))
            });
        card
    }

    fn charging_check(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.watch_task.is_some();
        let input = window.use_keyed_state("watch-seconds", cx, |window, cx| {
            InputState::new(window, cx).default_value("300")
        });
        div()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("watch.title")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("watch.instructions")),
            )
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .items_center()
                    .child(Input::new(&input).w_24().disabled(busy))
                    .child(div().child(t!("watch.seconds")))
                    .child(
                        Button::new("watch-charge")
                            .outline()
                            .label(if busy {
                                t!("watch.cancel")
                            } else {
                                t!("watch.start")
                            })
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if view.watch_task.take().is_some() {
                                    view.watch_report = Some((false, t!("watch.cancelled")));
                                } else {
                                    match input.read(cx).value().trim().parse::<u64>() {
                                        Ok(seconds) if seconds > 0 => {
                                            view.watch_energy(seconds, cx)
                                        }
                                        _ => {
                                            view.watch_report =
                                                Some((true, t!("watch.invalid_duration")))
                                        }
                                    }
                                }
                                cx.notify();
                            })),
                    ),
            )
            .when_some(self.watch_report.clone(), |this, (error, message)| {
                this.child(Self::feedback(error, message, cx))
            })
    }

    fn watch_energy(&mut self, seconds: u64, cx: &mut Context<Self>) {
        self.watch_report = Some((false, t!("watch.progress", seconds = seconds)));
        self.watch_task = Some(cx.spawn(async move |this, cx| {
            let result = cli_output(&["status", "--json", "--watch", &seconds.to_string()])
                .await
                .and_then(|stdout| {
                    serde_json::from_slice::<WatchResult>(&stdout)
                        .map_err(|_| t!("watch.invalid_result"))
                });
            let _ = this.update(cx, |view, cx| {
                view.watch_task = None;
                view.watch_report = Some(match result {
                    Ok(result) => (
                        false,
                        t!(
                            "watch.result",
                            flow = match result.flow.as_str() {
                                "no charge flow" => t!("watch.no_flow"),
                                "CHARGING" => t!("watch.charging"),
                                "DISCHARGING" => t!("watch.discharging"),
                                _ => result.flow,
                            },
                            delta = format!("{:+}", result.delta_mwh),
                            seconds = result.seconds
                        ),
                    ),
                    Err(error) => (true, error),
                });
                cx.notify();
            });
        }));
    }
}
