use crate::global::{GlobalState, RVimConfig, VIEvent, handle_global, handle_system};
use crate::parse_core::{ParserError, parse_str, token};
use crate::vim_infos::render_infos;
use anyhow::Error;
use dirs::cache_dir;
use log::error;
#[cfg(feature = "term")]
use rat_salsa::TermInit;
#[cfg(feature = "term")]
use rat_salsa::{
    Control, RunConfig, SalsaContext,
    dialog_stack::msgdialog::{msg_dialog_event, msg_dialog_render},
    poll::{PollCrossterm, PollRendered},
    run_tui,
};
#[cfg(feature = "wgpu")]
use rat_salsa_wgpu::{
    Control, RunConfig, SalsaContext, WindowBounds,
    backend::cursor::CursorStyle,
    dialog_stack::msgdialog::{msg_dialog_event, msg_dialog_render},
    poll::PollRendered,
    run_tui,
};
#[cfg(feature = "wgpu")]
use rat_theme4::RatWidgetColor;
use rat_theme4::palette::Colors;
use rat_theme4::{StyleName, WidgetStyle, create_salsa_theme};
use rat_vim::event::VimOutcome;
use rat_vim::vi_status::VIStatus;
use rat_vim::{STYLE_FIND, STYLE_MATCHES, VI};
use rat_widget::event::{HandleEvent, Regular, ct_event, event_flow};
use rat_widget::focus::{FocusBuilder, FocusFlag, HasFocus};
use rat_widget::layout::LayoutOuter;
use rat_widget::list::ListState;
use rat_widget::msgdialog::MsgDialogState;
use rat_widget::scrolled::Scroll;
use rat_widget::splitter::{ResizeConstraint, Split, SplitResize, SplitState, SplitType};
use rat_widget::text::HasScreenCursor;
use rat_widget::textarea::{TextArea, TextAreaState, TextWrap};
use ratatui::buffer::Buffer;
#[cfg(feature = "term")]
use ratatui::crossterm::cursor::SetCursorStyle;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
#[cfg(feature = "wgpu")]
use ratatui::style::Color;
use ratatui::style::Style;
use ratatui::widgets::StatefulWidget;
use std::env::args;
use std::fs;
use std::fs::create_dir_all;
use std::path::PathBuf;

mod global;
mod parse_core;
mod vim_infos;

fn main() -> Result<(), Error> {
    setup_logging()?;

    let mut config = RVimConfig::load()?;

    let mut args = args();
    args.next();
    config.load_file = {
        let mut load = Vec::new();
        for arg1 in args {
            for path in glob::glob(&arg1)? {
                let mut path = path?;
                // need __some__ parent directory
                if path.parent().is_none() || path.parent() == Some(&PathBuf::from("")) {
                    path = PathBuf::from(".").join(path);
                }
                load.push(path);
            }
        }
        load.get(0).cloned()
    };
    if let Some(file) = &config.load_file {
        let n = file.file_name().map(|v| v.to_string_lossy());
        config.load_name = n.map(|v| v.to_string()).unwrap_or_default();
    }

    let theme = create_salsa_theme(&config.theme);

    #[cfg(feature = "wgpu")]
    let run_cfg = {
        let mut run_config = RunConfig::new()?
            .window_title("rvim")
            // .window_icon(MD_ICON.into(), 64, 64)
            .bg_color(theme.p.color_alias(Color::CONTAINER_BASE_BG))
            .cursor_style(CursorStyle::Block)
            .poll(PollRendered);
        if !config.font.is_empty() {
            run_config = run_config.font_family(config.font.clone());
        }
        run_config = run_config.font_size(config.font_size);
        if !config.window.is_empty() {
            let w = config.window.parse::<WindowBounds>().expect("window");
            run_config = run_config.window_bounds(w);
        }

        run_config
    };
    #[cfg(feature = "term")]
    let run_cfg = RunConfig::default()? //
        .poll(PollCrossterm)
        .poll(PollRendered)
        .term_init(TermInit {
            cursor: SetCursorStyle::BlinkingBlock,
            ..Default::default()
        });

    let mut global = GlobalState::new(config, theme);
    let mut state = Scenery::default();

    run_tui(init, render, event, error, &mut global, &mut state, run_cfg)?;

    global.cfg.store(&state)?;

    Ok(())
}

#[derive(Debug)]
pub struct Scenery {
    pub split: SplitState,
    pub edit: TextAreaState,
    pub edit_vi: VI,
    pub info: ListState,
}

impl Default for Scenery {
    fn default() -> Self {
        Self {
            split: Default::default(),
            edit: Default::default(),
            edit_vi: Default::default(),
            info: Default::default(),
        }
    }
}

pub fn init(state: &mut Scenery, ctx: &mut GlobalState) -> Result<(), Error> {
    if let Some(load_file) = &ctx.cfg.load_file {
        let load = fs::read_to_string(load_file)?;
        state.edit.set_text(load);
        state.edit_vi.yank.file = ctx.cfg.load_name.clone();
    }
    state.edit.focus.set(true);

    if !ctx.cfg.split.0.is_empty() {
        state
            .split
            .restore_lengths(&ctx.cfg.split.0, &ctx.cfg.split.1, Direction::Horizontal);
    } else {
        state
            .split
            .restore_lengths(&[55, 0], &[0, 25], Direction::Horizontal);
    }

    Ok(())
}

pub fn render(
    area: Rect,
    buf: &mut Buffer,
    state: &mut Scenery,
    ctx: &mut GlobalState,
) -> Result<(), Error> {
    let r = Layout::vertical([
        Constraint::Fill(1), //
        Constraint::Length(1),
    ])
    .split(area);

    Split::new()
        .split_type(SplitType::FullEmpty)
        .constraints([Constraint::Fill(1), Constraint::Length(25)])
        .resize(SplitResize::Full)
        .resize_constraint(1, ResizeConstraint::Fixed)
        .hidden(1)
        .direction(Direction::Horizontal)
        .styles(ctx.theme.style(WidgetStyle::SPLIT))
        .render(r[0], buf, &mut state.split);

    TextArea::new()
        .hscroll(Scroll::new())
        .vscroll(Scroll::new())
        .text_style_idx(STYLE_FIND, ctx.theme.p.bg_style(Colors::Orange, 1))
        .text_style_idx(STYLE_MATCHES, ctx.theme.p.bg_style(Colors::Yellow, 1))
        .set_horizontal_max_offset(0x1FF)
        .styles(ctx.theme.style(WidgetStyle::TEXTAREA))
        .render(state.split.widget_areas[0], buf, &mut state.edit);

    if !state.split.widget_areas[1].is_empty() {
        render_infos(state.split.widget_areas[1], buf, state, ctx)?;
    }

    let normal_style = ctx
        .theme
        .p
        .high_contrast(ctx.theme.p.color(Colors::LimeGreen, 1));
    let insert_style = ctx
        .theme
        .p
        .high_contrast(ctx.theme.p.color(Colors::Orange, 2));
    let visual_style = ctx
        .theme
        .p
        .high_contrast(ctx.theme.p.color(Colors::Yellow, 2));

    VIStatus::new()
        .style(ctx.theme.style(Style::STATUS_BASE))
        .pos_style(ctx.theme.style(Style::STATUS_BASE))
        .normal_style(normal_style)
        .insert_style(insert_style)
        .visual_style(visual_style)
        .start(format!("R {:05.0?} ", ctx.last_render()))
        .start(format!("E {:05.0?} ", ctx.last_event()))
        .start(ctx.cfg.load_name.as_str())
        .start(" ")
        .render(r[1], buf, &mut (&mut state.edit, &mut state.edit_vi));

    ctx.set_screen_cursor(state.edit_vi.screen_cursor().or(state.edit.screen_cursor()));

    Ok(())
}

impl HasFocus for Scenery {
    fn build(&self, builder: &mut FocusBuilder) {
        builder.widget(&self.split);
        builder.widget(&self.edit);
        builder.widget(&self.info);
    }

    fn focus(&self) -> FocusFlag {
        unimplemented!()
    }

    fn area(&self) -> Rect {
        unimplemented!()
    }
}

fn event(
    event: &VIEvent,
    state: &mut Scenery,
    ctx: &mut GlobalState,
) -> Result<Control<VIEvent>, Error> {
    ctx.set_focus(FocusBuilder::rebuild_for(state, ctx.take_focus()));

    if let VIEvent::Event(event) = event {
        ctx.handle_focus(event);

        event_flow!(handle_system(event, ctx)?);
        event_flow!(handle_global(event, ctx)?);

        match event {
            ct_event!(keycode press F(4)) => event_flow!({
                if state.split.is_hidden(1) {
                    state.split.show_split(1);
                } else {
                    state.split.hide_split(1);
                }
                Control::Changed
            }),
            _ => {}
        }

        event_flow!(state.split.handle(event, Regular));

        event_flow!(match state.edit.handle(event, &mut state.edit_vi)? {
            VimOutcome::Invalid => {
                match parse_cmd(&state.edit_vi.cmd_unknown) {
                    Ok(v) => v,
                    Err(ParserError::Incomplete) => {
                        state.edit_vi.retry_unknown();
                        Control::Changed
                    }
                    Err(ParserError::Invalid) => Control::Changed,
                }
            }
            r => r.into(),
        });

        event_flow!(state.info.handle(event, Regular));
    }

    match event {
        VIEvent::SaveFile => {}
        VIEvent::SetTextWrap(w) => event_flow!({
            state.edit.set_text_wrap(*w);
            Control::Changed
        }),
        _ => {}
    }

    Ok(Control::Continue)
}

fn parse_cmd(mut cmd: &str) -> Result<Control<VIEvent>, ParserError> {
    let cmd = &mut cmd;
    match token(cmd)? {
        ':' => {
            if parse_str(cmd, "w")? {
                return Ok(Control::Event(VIEvent::SaveFile));
            } else if parse_str(cmd, "x")? || parse_str(cmd, "q")? {
                return Ok(Control::Quit);
            } else if parse_str(cmd, "se")? {
                if parse_str(cmd, "wrap")? && parse_str(cmd, "=")? {
                    let v = match token(cmd)? {
                        v @ ('0' | '1' | '2') => v,
                        _ => Err(ParserError::Invalid)?,
                    };
                    parse_str(cmd, "\n")?;
                    match v {
                        '0' => return Ok(Control::Event(VIEvent::SetTextWrap(TextWrap::Shift))),
                        '1' => return Ok(Control::Event(VIEvent::SetTextWrap(TextWrap::Word(8)))),
                        '2' => return Ok(Control::Event(VIEvent::SetTextWrap(TextWrap::Hard))),
                        _ => unreachable!(),
                    }
                } else {
                    return Err(ParserError::Incomplete);
                }
            }
        }
        _ => {}
    }
    Err(ParserError::Invalid)
}

fn error(
    error: Error, //
    _state: &mut Scenery,
    ctx: &mut GlobalState,
) -> Result<Control<VIEvent>, Error> {
    let state = MsgDialogState::new();
    state.append(format!("{:?}", error).as_str());

    ctx.dialogs().push(
        msg_dialog_render(
            LayoutOuter::new()
                .width(Constraint::Percentage(40))
                .height(Constraint::Percentage(40))
                .center(),
            ctx.theme.style(WidgetStyle::MSG_DIALOG),
        ),
        msg_dialog_event(|| VIEvent::NoOp),
        state,
    );
    error!("{:?}", error);
    Ok(Control::Changed)
}

fn setup_logging() -> Result<(), Error> {
    if let Some(cache) = cache_dir() {
        let log_file = if cfg!(debug_assertions) {
            PathBuf::from("log.log")
        } else {
            let log_path = cache.join("rvim");
            if !log_path.exists() {
                create_dir_all(&log_path)?;
            }
            log_path.join("log.log")
        };

        _ = fs::remove_file(&log_file);
        fern::Dispatch::new()
            .level_for("wgpu_core", log::LevelFilter::Info)
            .level_for("wgpu_hal", log::LevelFilter::Info)
            .level_for("naga", log::LevelFilter::Info)
            .level_for("rat_wgpu", log::LevelFilter::Info)
            .format(|out, message, record| {
                out.finish(format_args!(
                    "{:?}:{:?}: {}",
                    record.module_path(),
                    record.level(),
                    message
                ))
            })
            .chain(fern::log_file(&log_file)?)
            .apply()?;
    }
    Ok(())
}
