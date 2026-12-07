use super::*;
impl App {
    pub(super) fn macro_editor(&mut self, ui: &mut egui::Ui) {
        if let Some(status) = &self.editor.snapshot.macro_status {
            ui.label(status);
        }
        ui.heading("Macros");
        ui.label(
            RichText::new("Build key sequences with explicit timing and playback modes.")
                .color(MUTED),
        );
        ui.add_space(14.);
        ui.horizontal(|ui| {
            if ui.button("New macro").clicked() {
                if self.macro_dirty {
                    self.notice = Some(("Save or discard the current macro first.".into(), true));
                } else {
                    self.macro_draft = Some(MacroDefinition::new("New macro"));
                    self.macro_dirty = true;
                }
            }
            ui.add_enabled(false, egui::Button::new("Record"))
                .on_hover_text("Physical input recording is not connected yet.")
                .clicked();
            if ui.button("Stop playback").clicked() {
                self.send(Request::CancelMacro);
            }
        });
        ui.add_space(12.);
        ui.columns(2,|columns|{
   for item in self.editor.snapshot.macros.clone(){if columns[0].selectable_label(self.macro_draft.as_ref().is_some_and(|m|m.id==item.id),&item.name).clicked(){if self.macro_dirty{self.notice=Some(("Save or discard current macro edits first.".into(),true));}else{self.macro_draft=Some(item);}}}
   let ui=&mut columns[1];let Some(mut draft)=self.macro_draft.clone()else{ui.label("Create a macro or choose one from the list.");return;};let before=draft.clone();ui.label("Name");ui.text_edit_singleline(&mut draft.name);
   let mode_label=match draft.mode{RepeatMode::Once=>"No repeat",RepeatMode::Count(_)=>"Repeat count",RepeatMode::Toggle=>"Until stopped",RepeatMode::WhileHeld=>"While held (requires trigger)"};egui::ComboBox::from_id_salt("macro_mode").selected_text(mode_label).show_ui(ui,|ui|{ui.selectable_value(&mut draft.mode,RepeatMode::Once,"No repeat");if ui.selectable_label(matches!(draft.mode,RepeatMode::Count(_)),"Repeat count").clicked(){draft.mode=RepeatMode::Count(3);}ui.selectable_value(&mut draft.mode,RepeatMode::Toggle,"Until stopped");});if let RepeatMode::Count(count)=&mut draft.mode{ui.add(egui::DragValue::new(count).range(1..=1000).prefix("Cycles "));}
   ui.add_space(12.);let mut remove=None;let mut movement=None;
   for(i,step)in draft.steps.iter_mut().enumerate(){ui.push_id(i,|ui|{ui.horizontal(|ui|{ui.label(format!("{}",i+1));match step{MacroStep::KeyDown(code)=>{ui.label("Press key");ui.add(egui::DragValue::new(code).range(1..=767));},MacroStep::KeyUp(code)=>{ui.label("Release key");ui.add(egui::DragValue::new(code).range(1..=767));},MacroStep::Delay(ms)=>{ui.label("Wait");ui.add(egui::DragValue::new(ms).range(0..=60000).suffix(" ms"));},MacroStep::Text(text)=>{ui.label("Text (layout support pending)");ui.text_edit_singleline(text);}}
if i>0&&ui.small_button("Up").clicked(){movement=Some((i,i-1));}
if ui.small_button("Remove").clicked(){remove=Some(i);}});});}
   if let Some(i)=remove{draft.steps.remove(i);}
if let Some((a,b))=movement&& a<draft.steps.len(){draft.steps.swap(a,b);}
   ui.horizontal(|ui|{ui.label("Key");ui.add(egui::DragValue::new(&mut self.key_code).range(1..=767));if ui.button("Add press & release").clicked(){draft.steps.extend([MacroStep::KeyDown(self.key_code),MacroStep::Delay(50),MacroStep::KeyUp(self.key_code)]);}
if ui.button("Add delay").clicked(){draft.steps.push(MacroStep::Delay(100));}});
   ui.label(RichText::new("Key codes follow Linux input definitions (57 = Space, 30 = A, 29 = Left Ctrl). Playback requires access to /dev/uinput.").small().color(MUTED));
   if draft!=before{self.macro_dirty=true;}self.macro_draft=Some(draft.clone());ui.add_space(10.);ui.horizontal(|ui|{if ui.add_enabled(self.pending==0,egui::Button::new("Save macro")).clicked(){match draft.validate(){Ok(())=>self.send(Request::SaveMacro{definition:draft.clone()}),Err(e)=>self.notice=Some((e.to_string(),true))}}
if ui.add_enabled(!self.macro_dirty&&self.editor.snapshot.macros.iter().any(|m|m.id==draft.id),egui::Button::new("Run saved macro")).clicked(){self.send(Request::RunMacro{id:draft.id});}
if ui.button("Discard edits").clicked(){self.macro_draft=self.editor.snapshot.macros.iter().find(|m|m.id==draft.id).cloned();self.macro_dirty=false;}});
   if ui.button("Delete saved macro").clicked(){self.send(Request::DeleteMacro{id:draft.id});}
  });
    }
}
