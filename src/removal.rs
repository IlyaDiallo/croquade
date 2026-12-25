//! Removing an object of the person's own: asked first, and it can be taken back.
use super::*;
use crate::library::Removed;

#[derive(Default)]
pub(super) struct Removal{
    /// The object that the question is about.
    pub ask:Option<&'static Template>,
    /// The last one removed.
    gone:Option<Removed>,
    error:String,
}
/// The bin of an object.
pub(super) fn bin(ui:&mut Ui,name:&str)->bool{
    ui.small_button("🗑").on_hover_text(format!("Supprimer « {name} »")).clicked()
}
impl Removal{
    /// The question, when there is one.
    pub fn window(&mut self,ctx:&egui::Context){
        let Some(t)=self.ask else{return};
        let (mut go,mut stop)=(false,false);
        let shown=egui::Modal::new(egui::Id::unique("object_removal")).show(ctx,|ui|{
            ui.set_width(340.);
            ui.heading(format!("Supprimer « {} » ?",t.name));
            ui.add_space(6.);
            ui.label("Il disparaît de vos objets. Les films où il est déjà posé ne changent pas.");
            ui.add_space(8.);
            ui.horizontal(|ui|{
                go=ui.add(egui::Button::new(RichText::new("Supprimer l’objet").strong().color(Color32::WHITE)).fill(Color32::from_rgb(178,58,40))).clicked();
                stop=ui.button("Garder").clicked();
            });
        });
        if go{
            match crate::library::remove(t){
                Ok(r)=>{self.gone=Some(r);self.error.clear();}
                Err(e)=>self.error=e,
            }
        }
        if go||stop||shown.should_close(){self.ask=None;}
    }
    /// What was removed, and the way back.
    pub fn line(&mut self,ui:&mut Ui){
        if !self.error.is_empty(){ui.colored_label(Color32::from_rgb(162,55,29),&self.error);}
        let Some(r)=&self.gone else{return};
        let mut back=false;
        ui.horizontal_wrapped(|ui|{
            ui.label(format!("« {} » supprimé.",r.name));
            back=ui.small_button("Rétablir").on_hover_text("Le remet dans vos objets").clicked();
        });
        if back{
            match crate::library::restore(r){
                Ok(())=>{self.gone=None;self.error.clear();}
                Err(e)=>self.error=e,
            }
        }
    }
}
