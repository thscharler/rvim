use crate::Scenery;
use crate::global::GlobalState;
use anyhow::Error;
#[cfg(feature = "term")]
use rat_salsa::SalsaContext;
#[cfg(feature = "wgpu")]
use rat_salsa_wgpu::SalsaContext;
use rat_theme4::WidgetStyle;
use rat_widget::list::{List, ListStyle};
use rat_widget::scrolled::Scroll;
use rat_widget::util::revert_style;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{Block, Padding, StatefulWidget};

pub fn render_infos(
    area: Rect,
    buf: &mut Buffer,
    state: &mut Scenery,
    ctx: &mut GlobalState,
) -> Result<(), Error> {
    let mut list_style: ListStyle = ctx.theme.style(WidgetStyle::LIST);
    list_style.style = revert_style(list_style.style);

    List::new([
        format!("mode     {:?}", state.edit_vi.mode),
        format!("cmd      {:?}", state.edit_vi.cmd_str),
        format!("cmd.unkn {:?}", state.edit_vi.cmd_unknown),
        format!("cmd.pars {:?}", state.edit_vi.cmd_parsed),
        format!("cmd.exec {:#?}", state.edit_vi.cmd_executed),
        format!("rpt      {:#?}", state.edit_vi.repeat_cmd),
        format!("rpt.tx   {:?}", state.edit_vi.repeat_insert_text),
        format!("fnd      {:#?}", state.edit_vi.finds.find),
        format!("fnd.term {:#?}", state.edit_vi.finds.term),
        format!("fnd.row  {:#?}", state.edit_vi.finds.row),
        format!("fnd.dir  {:#?}", state.edit_vi.finds.dir),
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
        format!(".*.tmp   {:#?}", state.edit_vi.matches.preview),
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
        format!("vi.blk   {:#?}", state.edit_vi.visual.mode),
        format!("vi.drag  {:#?}", state.edit_vi.visual.drag_start),
        format!("vi.anch  {:#?}", state.edit_vi.visual.anchor),
        format!("vi.lead  {:#?}", state.edit_vi.visual.lead),
        format!("vi.old_a {:#?}", state.edit_vi.visual.last_anchor),
        format!("mk.old_l {:#?}", state.edit_vi.visual.last_lead),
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
    .render(area, buf, &mut state.info);

    Ok(())
}
