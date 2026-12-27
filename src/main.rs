use crate::global::{GlobalState, RVimConfig, VIEvent};
use anyhow::{Error, anyhow};
use dirs::cache_dir;
use log::error;
#[cfg(feature = "term")]
use rat_salsa::{
    Control, RunConfig, SalsaContext,
    poll::{PollCrossterm, PollQuit, PollRendered, PollTasks},
    run_tui,
};
use rat_salsa_wgpu::WindowBounds;
#[cfg(feature = "wgpu")]
use rat_salsa_wgpu::{
    Control, RunConfig, SalsaContext,
    backend::font::installed_mono_fonts,
    poll::{PollQuit, PollRendered, PollTasks},
    run_tui,
};
use rat_theme4::palette::Colors;
use rat_theme4::{StyleName, WidgetStyle, create_salsa_theme, salsa_themes};
use rat_vim::vi_status::VIStatus;
use rat_vim::{STYLE_FIND, STYLE_MATCHES, VI};
use rat_widget::event::{HandleEvent, Regular, ct_event, event_flow};
use rat_widget::focus::{FocusBuilder, FocusFlag, HasFocus};
use rat_widget::list::{List, ListState, ListStyle};
use rat_widget::scrolled::Scroll;
use rat_widget::splitter::{ResizeConstraint, Split, SplitResize, SplitState, SplitType};
use rat_widget::text::HasScreenCursor;
use rat_widget::text::cursor::{CursorType, set_cursor_type};
use rat_widget::textarea::{TextArea, TextAreaState};
use rat_widget::util::revert_style;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Padding, StatefulWidget};
use std::env::args;
use std::fs;
use std::fs::create_dir_all;
use std::path::PathBuf;

mod global;

fn main() -> Result<(), Error> {
    setup_logging()?;
    set_cursor_type(CursorType::RenderedCursor);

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

    let theme = create_salsa_theme(&config.theme);

    #[cfg(feature = "wgpu")]
    let Some(font) = installed_mono_fonts().first().map(|v| v.clone()) else {
        return Err(anyhow!("Can't find any monospaced font."));
    };

    #[cfg(feature = "wgpu")]
    let run_cfg = {
        let mut r = RunConfig::new()?
            .window_title("rvim")
            // .window_icon(MD_ICON.into(), 64, 64)
            .font_family(font)
            .bg_color(theme.p.color_alias("container-base.bg"))
            .poll(PollTasks::default())
            // .poll(PollTimers::default())
            .poll(PollRendered)
            .poll(PollQuit);
        if !config.font.is_empty() {
            r = r.font_family(config.font.clone());
        }
        r = r.font_size(config.font_size.max(7));
        if !config.window.is_empty() {
            let w = config.window.parse::<WindowBounds>().expect("window");
            r = r.window_bounds(w);
        }
        r
    };
    #[cfg(feature = "term")]
    let run_cfg = RunConfig::default()?
        .poll(PollCrossterm)
        .poll(PollTasks::default())
        .poll(PollRendered)
        .poll(PollQuit);

    let mut global = GlobalState::new(config, theme);
    let mut state = Scenery::default();

    run_tui(init, render, event, error, &mut global, &mut state, run_cfg)?;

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
        let mut z = Self {
            split: Default::default(),
            edit: Default::default(),
            edit_vi: Default::default(),
            info: Default::default(),
        };
        z.split
            .restore_lengths(&[55, 0], &[0, 25], Direction::Horizontal);
        z
    }
}

pub fn init(state: &mut Scenery, ctx: &mut GlobalState) -> Result<(), Error> {
    if let Some(load_file) = &ctx.cfg.load_file {
        let load = fs::read_to_string(load_file)?;
        state.edit.set_text(load);
    }
    state.edit.focus.set(true);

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
        .set_horizontal_max_offset(0xFFFF)
        .styles(ctx.theme.style(WidgetStyle::TEXTAREA))
        .render(state.split.widget_areas[0], buf, &mut state.edit);

    let mut list_style: ListStyle = ctx.theme.style(WidgetStyle::LIST);
    list_style.style = revert_style(list_style.style);

    List::new([
        format!("mode     {:?}", state.edit_vi.mode),
        format!("cmd      {:?}", state.edit_vi.cmd_str),
        format!("cmd.stt  {:?}", state.edit_vi.cmd_state),
        format!("exec     {:#?}", state.edit_vi.exec_cmd),
        format!("rpt      {:#?}", state.edit_vi.repeat_cmd),
        format!("rpt.tx   {:?}", state.edit_vi.repeat_insert_text),
        format!("fnd.term {:#?}", state.edit_vi.finds.term),
        format!("fnd.row  {:#?}", state.edit_vi.finds.row),
        format!("fnd.dir  {:#?}", state.edit_vi.finds.dir),
        format!("fnd.till {:#?}", state.edit_vi.finds.till),
        format!("fnd.ix   {:#?}", state.edit_vi.finds.idx),
        format!(
            "fnd.ls   {:#?}",
            state
                .edit_vi
                .finds
                .list
                .iter()
                .map(|v| v.0.clone())
                .take(10)
                .collect::<Vec<_>>()
        ),
        format!("fnd.sync {:#?}", state.edit_vi.finds.sync),
        format!(".*.term  {:#?}", state.edit_vi.matches.term),
        format!(".*.dir   {:#?}", state.edit_vi.matches.dir),
        format!(".*.tmp   {:#?}", state.edit_vi.matches.tmp),
        format!(".*.ix    {:#?}", state.edit_vi.matches.idx),
        format!(
            ".*.ls    {:#?}",
            state
                .edit_vi
                .matches
                .list
                .iter()
                .map(|v| v.0.clone())
                .take(10)
                .collect::<Vec<_>>()
        ),
        format!(".*.sync  {:#?}", state.edit_vi.matches.sync),
        format!("mk.marks {:#?}", state.edit_vi.marks.list),
        format!("mk.ins   {:#?}", state.edit_vi.marks.insert),
        format!("mk.anch  {:#?}", state.edit_vi.marks.visual_anchor),
        format!("mk.lead  {:#?}", state.edit_vi.marks.visual_lead),
        format!(
            "mk.chg   {:#?}",
            state
                .edit_vi
                .marks
                .change
                .iter()
                .rev()
                .take(10)
                .collect::<Vec<_>>()
        ),
        format!("mk.c_ix  {:#?}", state.edit_vi.marks.change_idx),
        format!(
            "mk.jmp   {:#?}",
            state
                .edit_vi
                .marks
                .jump
                .iter()
                .rev()
                .take(10)
                .collect::<Vec<_>>()
        ),
        format!("mk.j_ix  {:#?}", state.edit_vi.marks.jump_idx),
        format!("mk.sync  {:#?}", state.edit_vi.marks.sync),
        format!("vi.blk   {:#?}", state.edit_vi.visual.block),
        format!("vi.anch  {:#?}", state.edit_vi.visual.anchor),
        format!("vi.lead  {:#?}", state.edit_vi.visual.lead),
        format!(
            "vi.ls    {:#?}",
            state
                .edit_vi
                .visual
                .list
                .iter()
                .map(|v| v.0.clone())
                .take(10)
                .collect::<Vec<_>>()
        ),
        format!("vi.sync  {:#?}", state.edit_vi.visual.sync),
        format!("ynk.file {:#?}", state.edit_vi.yank.file),
        format!("ynk.name {:#?}", state.edit_vi.yank.named),
        format!("ynk.numb {:#?}", state.edit_vi.yank.numbered),
        format!("tmp      {:#?}", state.edit_vi.tmp),
    ])
    .varying_heights(true)
    .block(Block::new().padding(Padding::new(1, 0, 0, 0)))
    .scroll(Scroll::new())
    .styles(list_style)
    .render(state.split.widget_areas[1], buf, &mut state.info);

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
        .normal_style(normal_style)
        .insert_style(insert_style)
        .visual_style(visual_style)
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

        match event {
            ct_event!(resized) => event_flow!(Control::Changed),
            ct_event!(key press CONTROL-'q') => event_flow!({ Control::Quit }),
            #[cfg(feature = "wgpu")]
            ct_event!(keycode press F(11)) => event_flow!({
                match ctx.window().fullscreen() {
                    None => {
                        ctx.window()
                            .set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
                    }
                    Some(_) => {
                        ctx.window().set_fullscreen(None);
                    }
                }
                Control::Changed
            }),
            ct_event!(keycode press F(8)) => event_flow!({
                let themes = salsa_themes();
                let pos = themes
                    .iter()
                    .position(|v| *v == ctx.theme.name())
                    .unwrap_or(0);
                let pos = (pos + 1) % themes.len();
                ctx.theme = create_salsa_theme(&themes[pos]);
                ctx.cfg.theme = themes[pos].to_string();
                Control::Changed
            }),
            ct_event!(keycode press SHIFT-F(8)) => event_flow!({
                let themes = salsa_themes();
                let pos = themes
                    .iter()
                    .position(|v| *v == ctx.theme.name())
                    .unwrap_or(0);
                let pos = if pos == 0 {
                    themes.len().saturating_sub(1)
                } else {
                    pos - 1
                };
                ctx.theme = create_salsa_theme(&themes[pos]);
                ctx.cfg.theme = themes[pos].to_string();
                Control::Changed
            }),
            #[cfg(feature = "wgpu")]
            ct_event!(keycode press CONTROL-F(8)) => event_flow!({
                let font = ctx.font_family();
                let installed = installed_mono_fonts();

                let idx = installed.iter().position(|v| v == &font);
                let new_idx = if let Some(idx) = idx {
                    if idx + 1 >= installed.len() {
                        0
                    } else {
                        idx + 1
                    }
                } else {
                    0
                };
                _ = ctx.set_font_family(installed[new_idx].as_str());
                Control::Changed
            }),
            #[cfg(feature = "wgpu")]
            ct_event!(keycode press CONTROL_SHIFT-F(8)) => event_flow!({
                let font = ctx.font_family();
                let installed = installed_mono_fonts();

                let idx = installed.iter().position(|v| v == &font);
                let new_idx = if let Some(idx) = idx {
                    if idx == 0 {
                        installed.len().saturating_sub(1)
                    } else {
                        idx - 1
                    }
                } else {
                    0
                };
                _ = ctx.set_font_family(installed[new_idx].as_str());
                Control::Changed
            }),
            _ => {}
        }

        event_flow!(state.split.handle(event, Regular));
        event_flow!(state.edit.handle(event, &mut state.edit_vi)?);
        event_flow!(state.info.handle(event, Regular));
    } else if &VIEvent::Quit == event {
        event_flow!(Control::Quit)
    }

    Ok(Control::Continue)
}

fn error(
    error: Error, //
    _state: &mut Scenery,
    _ctx: &mut GlobalState,
) -> Result<Control<VIEvent>, Error> {
    error!("{:?}", error);
    Ok(Control::Continue)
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
            .format(|out, message, record| {
                if record.target().starts_with("wgpu_core::")
                    || record.target().starts_with("wgpu_hal::")
                    || record.target().starts_with("naga::")
                {
                    // noop
                } else {
                    out.finish(format_args!("{}: {}", record.target(), message))
                }
            })
            .chain(fern::log_file(&log_file)?)
            .apply()?;
    }
    Ok(())
}
