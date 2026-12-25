//! Making a skeleton in the workshop: bones that are added, moved, named, put on both flanks
//! and removed, and skeletons kept for other models.
use super::*;
use crate::anatomy::{Anatomy,INSECT,MOST,OWN};
use crate::solid::dist;

/// What the hand is doing with the bones.
#[derive(Default)]
pub(super) struct Bench{
    /// The chosen bone.
    pub picked:Option<usize>,
    /// Pulling from the skeleton adds a bone instead of moving a joint.
    pub grow:bool,
    /// A click on a bone removes it.
    pub cut:bool,
    /// The bone under the pointer, when it is about to be removed.
    over:Option<usize>,
    /// A bone being drawn, from its first point.
    fresh:Option<usize>,
    name:String,
    kept:Option<Vec<Kept>>,
}
/// A skeleton kept for other models, with the frame of the drawing it was made on.
#[derive(Clone,serde::Serialize,serde::Deserialize)]
struct Kept{nom:String,profil:bool,cadre:[f32;4],squelette:Anatomy}
/// The frame of a skeleton made on an empty page.
const PAGE:[f32;4]=[20.,20.,280.,300.];
fn folder()->PathBuf{crate::library::dir().with_file_name("Squelettes")}
fn file(name:&str)->PathBuf{folder().join(format!("{}.json",crate::model::safe_file_name(name.trim())))}
fn read()->Vec<Kept>{
    let mut v:Vec<Kept>=std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|e|e.path())
        .filter(|p|p.extension().is_some_and(|x|x=="json"))
        .filter_map(|p|serde_json::from_str::<Kept>(&std::fs::read_to_string(p).ok()?).ok())
        .filter(|k|k.squelette.free()).collect();
    v.sort_by_key(|k|k.nom.to_lowercase());v
}
fn write(k:&Kept)->Result<(),String>{
    std::fs::create_dir_all(folder()).map_err(|e|e.to_string())?;
    let path=file(&k.nom);
    let fresh=path.with_extension("nouveau");
    std::fs::write(&fresh,serde_json::to_string_pretty(k).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    std::fs::rename(&fresh,&path).map_err(|e|e.to_string())
}

impl SketchPad{
    /// The page, or the drawing already on it.
    fn room(&self)->[f32;4]{
        if self.views[0].iter().all(|l|l.len()<2){PAGE}else{crate::sketch::bounds(&self.views[0])}
    }
    pub(super) fn insect(&self)->Anatomy{
        let side=self.side.is_some();
        let a=Anatomy::insect(side);
        if self.views[0].iter().all(|l|l.len()<2){a}else{a.framed(if side{[22.,80.,292.,272.]}else{[34.,20.,266.,284.]},self.room())}
    }
    pub(super) fn new_skeleton(&mut self){
        self.checkpoint();
        self.anatomy=Anatomy::seed(self.room(),self.side.is_some());
        self.tool=2;self.bones=true;self.picked=None;
        self.hold(true,false);self.bench.picked=Some(0);self.bench.name.clear();
    }
    /// What the next gesture does to the bones: move, add or remove.
    pub(super) fn hold(&mut self,grow:bool,cut:bool){self.bench.grow=grow;self.bench.cut=cut;self.bench.over=None;}
    /// Turns a ready-made skeleton into bones that can be changed.
    pub(super) fn loosen(&mut self){
        let once=if self.side.is_some(){self.once()}else{[false;2]};
        // Wings drawn apart have their own joints.
        let bare=self.anatomy.kind==3&&self.side.iter().any(|s|s.pieces.iter().any(|p|p.kind==crate::solid::pieces::WING));
        self.checkpoint();
        self.anatomy=self.anatomy.loose(once,bare);
        self.tool=2;self.bones=true;self.picked=None;self.bench.picked=None;self.hold(false,false);
    }
    /// Where a kept skeleton goes: over the drawing, or on the page as it was made.
    fn laid(&self,k:&Kept)->Anatomy{
        let mut b=crate::sketch::bounds(&vec![k.squelette.points.clone()]);
        if self.views[0].iter().all(|l|l.len()<2){
            let k0=(270./(b[2]-b[0]).max(1.)).min(290./(b[3]-b[1]).max(1.)).min(1.);
            let inside=b[0]>=5.&&b[1]>=5.&&b[2]<=295.&&b[3]<=315.;
            if inside{return k.squelette.clone()}
            let (w,h)=((b[2]-b[0]).max(1.)*k0*0.5,(b[3]-b[1]).max(1.)*k0*0.5);
            return k.squelette.clone().framed([b[0],b[1],b[0]+(b[2]-b[0]).max(1.),b[1]+(b[3]-b[1]).max(1.)],[150.-w,160.-h,150.+w,160.+h])
        }
        // Its drawing gives the frame, unless there was none.
        if k.cadre==PAGE{let m=0.06*(b[2]-b[0]).max(b[3]-b[1]);b=[b[0]-m,b[1]-m,b[2]+m,b[3]+m];}
        else{b=[b[0].min(k.cadre[0]),b[1].min(k.cadre[1]),b[2].max(k.cadre[2]),b[3].max(k.cadre[3])];}
        k.squelette.clone().framed(b,self.room())
    }
    /// A small skeleton of one's own (used by the checks).
    pub(super) fn show_own(&mut self){
        self.set_side(true);self.new_skeleton();
        let b=self.anatomy.bones[0].clone();
        let ([x,y],[u,v])=(self.anatomy.points[b.from],self.anatomy.points[b.to]);
        self.anatomy.grow(0,Ok(b.to),[u+30.,v-50.]);
        if let Some(leg)=self.anatomy.grow(0,Err([x+12.,y+6.]),[x+4.,y+70.]){self.anatomy.double(leg,true);self.bench.picked=Some(leg);}
    }
    /// The bones, the joints and what carries each of them.
    pub(super) fn draw_bones(&self,painter:&Painter,pos:&dyn Fn([f32;2])->Pos2){
        let a=&self.anatomy;
        let working=self.tool==2;
        let blue=if working||self.views[0].is_empty(){Color32::from_rgb(79,142,201)}else{Color32::from_rgb(125,172,216)};
        let skull=a.skull();
        let doomed=self.bench.over.filter(|b|working&&self.bench.cut&&*b<a.bones.len()).map_or(vec![],|b|a.branch(b));
        let red=Color32::from_rgb(200,52,36);
        for (i,b) in a.bones.iter().enumerate(){
            let [p,q]=a.ends(i).map(pos);
            // A bone that begins away from the one that carries it.
            if i>0{
                let [u,v]=a.ends(b.on);
                if let Some(near)=[u,v].into_iter().min_by(|x,y|dist(*x,a.points[b.from]).total_cmp(&dist(*y,a.points[b.from]))).filter(|n|*n!=a.points[b.from]){
                    painter.extend(egui::Shape::dashed_line(&[pos(near),p],egui::Stroke::new(1.2,blue),4.,4.));
                }
            }
            let chosen=working&&self.bench.picked==Some(i);
            let going=doomed.contains(&i);
            let color=if going{red}else if chosen{ACCENT}else{blue};
            painter.line_segment([p,q],egui::Stroke::new(if chosen||going{4.}else if i==0{3.}else{1.9},color));
            // Seen a second time, a little behind: it is on both flanks.
            if b.both{let d=Vec2::new(-5.,-3.);painter.line_segment([p+d,q+d],egui::Stroke::new(1.,color.gamma_multiply(0.45)));}
        }
        let small:Vec<usize>=a.bones.iter().filter(|b|b.fold.is_some()).map(|b|b.to).collect();
        for (i,p) in a.points.iter().enumerate(){
            // Fingers are close together.
            let r=if working{6.}else{4.}*if small.contains(&i){0.6}else{1.};
            let head=skull.is_some_and(|k|a.bones[k].from==i||a.bones[k].to==i);
            painter.circle_filled(pos(*p),r,Color32::WHITE);
            painter.circle_stroke(pos(*p),r,egui::Stroke::new(2.,if head{ACCENT}else{blue}));
        }
        if working{if let Some(i)=doomed.first().copied().or(self.bench.picked).filter(|i|*i<a.bones.len()){
            let [p,q]=a.ends(i).map(pos);
            painter.text(p+(q-p)*0.5+Vec2::new(10.,-4.),Align2::LEFT_BOTTOM,&a.bones[i].name,egui::FontId::proportional(15.),if doomed.is_empty(){ACCENT}else{red});
        }}
    }
    /// Moves joints or adds bones with the pointer. `s`: pixels in one unit of the page.
    pub(super) fn bones_input(&mut self,ui:&Ui,resp:&egui::Response,page:&dyn Fn(Pos2)->[f32;2],s:f32){
        let all:Vec<usize>=(0..self.anatomy.bones.len()).collect();
        let joint=|a:&Anatomy,p:[f32;2],reach:f32|a.points.iter().enumerate().map(|(i,q)|(i,dist(*q,p))).filter(|v|v.1<reach).min_by(|a,b|a.1.total_cmp(&b.1)).map(|v|v.0);
        if self.bench.cut{
            let under=|a:&Self,p:Pos2|{let p=page(p);a.anatomy.nearest(&all,p).filter(|v|v.1<14./s).map(|v|v.0)};
            self.bench.over=resp.hover_pos().and_then(|p|under(self,p)).filter(|b|*b>0);
            if resp.drag_started(){
                self.message.clear();
                match ui.input(|i|i.pointer.press_origin()).and_then(|p|under(self,p)){
                    Some(0)=>self.message="Tous les os partent de l’os principal : il reste. Pour tout retirer, choisissez « Sans squelette » ou un autre squelette.".into(),
                    Some(b)=>{self.bench.picked=Some(b);self.drop_bone();self.bench.picked=None;self.bench.over=None;}
                    None=>{}
                }
            }
            return
        }
        if resp.drag_started(){
            let Some(p)=ui.input(|i|i.pointer.press_origin()).map(page) else{return};
            self.moving=None;self.bench.fresh=None;
            let point=joint(&self.anatomy,p,18./s);
            if self.bench.grow{
                if self.anatomy.bones.len()>=MOST{self.message=format!("Un squelette compte au plus {MOST} os.");return}
                // From a joint, from somewhere along a bone, or from beside the closest one.
                let (on,from)=if let Some(k)=point{
                    let on=self.bench.picked.filter(|&b|self.anatomy.bones.get(b).is_some_and(|b|b.to==k))
                        .or_else(||self.anatomy.bones.iter().position(|b|b.to==k)).or_else(||self.anatomy.bones.iter().position(|b|b.from==k).map(|b|self.anatomy.bones[b].on)).unwrap_or(0);
                    (on,Ok(k))
                }else{
                    let Some((b,away))=self.anatomy.nearest(&all,p) else{return};
                    let [u,v]=self.anatomy.ends(b);
                    let d=[v[0]-u[0],v[1]-u[1]];
                    let f=(((p[0]-u[0])*d[0]+(p[1]-u[1])*d[1])/(d[0]*d[0]+d[1]*d[1]).max(1e-6)).clamp(0.,1.);
                    (b,Err(if away<12./s{[u[0]+d[0]*f,u[1]+d[1]*f]}else{p}))
                };
                self.checkpoint();
                if let Some(n)=self.anatomy.grow(on,from,p){self.moving=Some(self.anatomy.bones[n].to);self.bench.fresh=Some(n);self.bench.picked=Some(n);}
            }else if let Some(k)=point{
                self.checkpoint();self.moving=Some(k);
                // The chosen bone stays chosen when one of its ends is moved.
                if !self.bench.picked.and_then(|b|self.anatomy.bones.get(b)).is_some_and(|b|b.from==k||b.to==k){
                    self.bench.picked=self.anatomy.bones.iter().position(|b|b.to==k).or_else(||self.anatomy.bones.iter().position(|b|b.from==k));
                }
            }else{self.bench.picked=self.anatomy.nearest(&all,p).filter(|v|v.1<14./s).map(|v|v.0);}
        }
        if let (true,Some(k),Some(p))=(resp.dragged(),self.moving,resp.interact_pointer_pos()){
            if let Some(q)=self.anatomy.points.get_mut(k){*q=page(p);}
        }
        if resp.drag_stopped(){
            self.moving=None;
            if let Some(n)=self.bench.fresh.take().filter(|n|*n<self.anatomy.bones.len()){
                let [u,v]=self.anatomy.ends(n);
                if dist(u,v)<8.{
                    // A mere click: the bone that was there is chosen instead.
                    if let Some(d)=self.undo.pop(){self.anatomy=d.anatomy;}
                    self.bench.picked=self.anatomy.nearest(&(0..self.anatomy.bones.len()).collect::<Vec<_>>(),v).filter(|b|b.1<14./s).map(|b|b.0);
                }else if self.side.is_some()&&!self.anatomy.bones[n].both&&(v[1]-u[1])>1.2*(v[0]-u[0]).abs(){
                    // What goes down to the ground is a leg.
                    self.anatomy.double(n,true);
                }
            }
        }
    }
    fn drop_bone(&mut self){
        let Some(b)=self.bench.picked.filter(|b|*b>0&&*b<self.anatomy.bones.len()) else{return};
        self.checkpoint();
        let on=self.anatomy.bones[b].on;
        self.anatomy.cut(b);
        self.bench.picked=Some(on);
    }
    #[cfg(test)]
    pub(super) fn keep_named(&mut self,name:&str){self.bench.name=name.into();self.keep_skeleton();}
    fn keep_skeleton(&mut self){
        let k=Kept{nom:self.bench.name.trim().to_owned(),profil:self.side.is_some(),cadre:self.room(),squelette:Anatomy{kind:OWN,..self.anatomy.clone()}};
        self.message=match write(&k){Ok(())=>format!("Squelette « {} » gardé : il est dans la liste pour vos autres dessins.",k.nom),Err(e)=>format!("Impossible de garder ce squelette : {e}")};
        self.bench.kept=None;
    }
}

/// The choice of a skeleton, and the tools to change one.
pub(super) fn panel(ui:&mut Ui,pad:&mut SketchPad){
    ui.strong("Squelette");
    let side=pad.side.is_some();
    for (k,name) in crate::anatomy::KINDS.iter().enumerate(){
        let name=if k==0&&side{"Sans squelette"}else{name};
        if ui.selectable_label(pad.anatomy.kind==k,name).clicked() && pad.anatomy.kind!=k{
            // Four legs only show from the side.
            if k==2{pad.set_side(true);}
            pad.checkpoint();pad.anatomy=pad.skeleton(k);pad.tool=0;pad.bench.picked=None;pad.hold(false,false);
        }
    }
    let kept=pad.bench.kept.get_or_insert_with(read).clone();
    let same=|k:&Kept,a:&Anatomy|a.kind==OWN&&a.alike(&k.squelette)&&a.bones.iter().zip(&k.squelette.bones).all(|(a,b)|a.name==b.name);
    let mut known=false;
    for k in kept.iter().filter(|k|k.profil==side){
        let on=same(k,&pad.anatomy);known|=on;
        ui.horizontal(|ui|{
            if ui.selectable_label(on,&k.nom).on_hover_text("Un squelette que vous avez gardé").clicked()&&!on{
                pad.checkpoint();
                pad.anatomy=pad.laid(k);
                pad.tool=2;pad.bones=true;pad.bench.picked=None;pad.hold(false,false);pad.bench.name=k.nom.clone();
            }
            ui.menu_button("🗑",|ui|if ui.button(format!("Retirer « {} » de la liste",k.nom)).clicked(){
                pad.message=match std::fs::remove_file(file(&k.nom)){Ok(())=>format!("« {} » retiré de la liste. Les modèles qui l’utilisent le gardent.",k.nom),Err(e)=>e.to_string()};
                pad.bench.kept=None;ui.close();
            });
        });
    }
    if pad.anatomy.kind==OWN&&!known{let _=ui.selectable_label(true,"Mon squelette");}
    if ui.button("✚ Créer un squelette").on_hover_text("Partez d’un seul os, puis tirez les autres").clicked(){pad.new_skeleton();}
    if !pad.anatomy.active(){return}
    ui.checkbox(&mut pad.bones,"Voir le squelette");
    if !pad.anatomy.free(){
        if ui.selectable_label(pad.tool==2,"Ajuster les articulations").clicked(){pad.tool=2;}
        ui.small("Déplacez les points bleus. Les deux points orange définissent la base et le haut de la tête.");
        // The legs of a profile that shows them all cannot be told apart once they are free.
        let once=if side{pad.once()}else{[true;2]};
        if ui.add_enabled(once==[true;2],egui::Button::new("Ajouter / supprimer des os")).on_hover_text("Ce squelette devient le vôtre : vous changez ses os un par un")
            .on_disabled_hover_text("Possible quand le profil montre une seule patte avant et une seule patte arrière : l’autre flanc les reprend").clicked(){pad.loosen();}
        if ui.add_enabled(once==[true;2],egui::Button::new("✋ Ajouter des doigts")).on_hover_text("Main, pied, patte : choisissez ensuite le dernier os du membre")
            .on_disabled_hover_text("Possible quand le profil montre une seule patte avant et une seule patte arrière : l’autre flanc les reprend").clicked(){
            pad.loosen();
            pad.message="Cliquez sur le dernier os d’un membre (main, pied, patte), puis réglez ses doigts à gauche.".into();
        }
        return
    }
    ui.horizontal_wrapped(|ui|{
        if ui.selectable_label(pad.tool==2&&!pad.bench.grow&&!pad.bench.cut,"Déplacer les points").clicked(){pad.tool=2;pad.hold(false,false);}
        if ui.selectable_label(pad.tool==2&&pad.bench.grow,"✚ Ajouter un os").clicked(){pad.tool=2;pad.hold(true,false);}
        if ui.selectable_label(pad.tool==2&&pad.bench.cut,"🗑 Supprimer un os").clicked(){pad.tool=2;pad.hold(false,true);pad.bench.picked=None;}
    });
    if pad.tool!=2{
        if pad.anatomy.kind==INSECT{ui.small("Dessinez autour du squelette. Vous pouvez lui ajouter ou lui retirer des os.");}
        return
    }
    ui.small(if pad.bench.cut{"Cliquez sur un os du dessin : il part avec ceux qui en dépendent. « Annuler » les rend."}else if pad.bench.grow{"Tirez depuis un point ou depuis un os : le nouvel os suivra celui d’où il part."}
        else{"Glissez les points bleus. Cliquez sur un os pour le nommer ou le supprimer."});
    if let Some(b)=pad.bench.picked.filter(|b|*b<pad.anatomy.bones.len()){
        ui.add_space(4.);
        let mut name=pad.anatomy.bones[b].name.clone();
        let edit=ui.add(egui::TextEdit::singleline(&mut name).char_limit(32).desired_width(170.).hint_text("Nom de l’os"));
        if edit.gained_focus(){pad.checkpoint();}
        if edit.changed(){pad.anatomy.bones[b].name=name;}
        super::digits::panel(ui,pad,b);
        // The fingers may have been made again.
        let b=pad.bench.picked.unwrap_or(0).min(pad.anatomy.bones.len()-1);
        if b==0{ui.small("L’os principal : le modèle entier bouge avec lui.");}
        else{
            if side{
                let mut both=pad.anatomy.bones[b].both;
                if ui.checkbox(&mut both,"Des deux côtés").on_hover_text("Patte, antenne, aile : un os sur chaque flanc, qui bougent séparément").changed(){
                    pad.checkpoint();pad.anatomy.double(b,both);
                }
            }
            let more=pad.anatomy.branch(b).len();
            let cut=ui.button(if more>1{format!("🗑 Supprimer ces {more} os")}else{"🗑 Supprimer cet os".into()}).on_hover_text("Avec ceux qui en partent").clicked();
            let free=ui.ctx().memory(|m|m.focused().is_none());
            if cut||free&&ui.input(|i|i.key_pressed(Key::Delete)||i.key_pressed(Key::Backspace)){pad.drop_bone();}
        }
    }
    if pad.anatomy.skull().is_none(){ui.small("Nommez un os « Tête » pour que la bouche et les oreilles le suivent.");}
    ui.add_space(4.);
    ui.label("Garder ce squelette pour d’autres dessins :");
    ui.horizontal(|ui|{
        ui.add(egui::TextEdit::singleline(&mut pad.bench.name).char_limit(40).desired_width(104.).hint_text("Nom"));
        let there=kept.iter().any(|k|file(&k.nom)==file(&pad.bench.name));
        if ui.add_enabled(!pad.bench.name.trim().is_empty(),egui::Button::new(if there{"Remplacer"}else{"Garder"})).clicked(){pad.keep_skeleton();}
    });
    ui.add_space(4.);
}
