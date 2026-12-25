//! The cases of the storyboard: inserting them anywhere, moving them with the pointer, and their
//! surface (a colour, an image).
use super::*;
use crate::still::{Picture,Still,LONGEST};
use std::sync::mpsc::{channel,Receiver,TryRecvError};

/// Asked by the person on one of the cases.
enum Act{Select(usize),Insert(usize),Copy(usize),Remove(usize),Take(usize)}
/// Images being chosen or read: they go in this case, or in new ones from this place on.
pub(super) struct Coming{into:Option<usize>,at:usize,found:Receiver<Vec<Result<(String,Picture),String>>>}

fn load(paths:Vec<PathBuf>)->Vec<Result<(String,Picture),String>>{
    paths.iter().map(|p|{
        let name=p.file_stem().map_or("Image".into(),|s|s.to_string_lossy().chars().take(40).collect());
        Ok((name,Picture::new(refs::read(p,LONGEST)?)?))
    }).collect()
}
/// The framing noted for a case.
pub(super) fn shot_name(p:&Panel)->&'static str{SHOTS[p.shot.min(SHOTS.len()-1)]}
/// Nothing in it but its surface: an image put among the cases, for instance.
fn only_surface(p:&Panel)->bool{p.still.is_some()&&p.sketch.objects.is_empty()&&p.decor.is_empty()}
/// 0 to 100 %.
fn opacity(ui:&mut Ui,v:&mut f32,on:bool){
    let mut n=(*v*100.).round();
    if ui.add_enabled(on,egui::Slider::new(&mut n,0.0..=100.).integer().suffix(" %").text("Opacité")).changed(){*v=n/100.;}
}
/// The surface of a case, under everything else.
pub(super) fn paint_still(p:&Painter,rect:Rect,still:Option<&Still>){
    let Some(s)=still else{return};
    let [r,g,b]=s.color;
    p.rect_filled(rect,0.,Color32::from_rgba_unmultiplied(r,g,b,(s.alpha*255.).round() as u8));
    let Some(pic)=&s.picture else{return};
    let (d,u)=s.place(pic.pixels());
    let to=Rect::from_min_max(rect.lerp_inside(Vec2::new(d[0],d[1])),rect.lerp_inside(Vec2::new(d[2],d[3])));
    p.image(texture(p.ctx(),pic),to,Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3])),Color32::from_white_alpha((s.picture_alpha*255.).round() as u8));
}
/// The image on the graphics card; those no longer shown are forgotten.
fn texture(ctx:&egui::Context,pic:&Picture)->egui::TextureId{
    type Known=std::collections::HashMap<u64,(egui::TextureHandle,u64)>;
    let (id,now)=(egui::Id::unique("stills"),ctx.cumulative_pass_nr());
    let known=ctx.data_mut(|d|d.get_temp_mut_or_default::<Known>(id).get_mut(&pic.id()).map(|t|{t.1=now;t.0.id()}));
    if let Some(t)=known{return t}
    let img=pic.pixels();
    let pixels=egui::ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw());
    let options=egui::TextureOptions{mipmap_mode:Some(egui::TextureFilter::Linear),..egui::TextureOptions::LINEAR};
    let t=ctx.load_texture("still",pixels,options);
    let shown=t.id();
    let gone:Vec<_>=ctx.data_mut(|d|{
        let k=d.get_temp_mut_or_default::<Known>(id);
        let old:Vec<u64>=k.iter().filter(|x|x.1.1+600<now).map(|x|*x.0).collect();
        k.insert(pic.id(),(t,now));
        old.iter().filter_map(|i|k.remove(i)).collect()
    });
    drop(gone);
    shown
}
/// The small « + » between two cases.
fn gap(ui:&mut Ui,at:usize,act:&mut Option<Act>){
    let (rect,resp)=ui.allocate_exact_size(Vec2::new(18.,96.),Sense::click());
    let on=resp.hovered();
    let (fill,ink)=if on{(ACCENT,Color32::WHITE)}else{(Color32::from_rgb(226,222,214),TEXT_SOFT)};
    ui.painter().circle_filled(rect.center(),9.,fill);
    ui.painter().text(rect.center(),Align2::CENTER_CENTER,"✚",egui::FontId::proportional(11.),ink);
    if resp.on_hover_text("Insérer une case ici").on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){*act=Some(Act::Insert(at));}
}

impl App{
    // -------------------------------------------------------- inserting, moving

    #[cfg(test)]
    pub(super) fn add_panel(&mut self){self.insert_case(self.sel_panel+1);}
    pub(super) fn insert_case(&mut self,at:usize){
        let at=at.min(self.project.panels.len());
        self.push_undo();
        let new=self.next_to(at);
        self.put_case(at,new);
        self.ready_models();
    }
    /// A new case that goes on with the set, the surface and the models of the one before.
    fn next_to(&self,at:usize)->Panel{
        let all=&self.project.panels;
        let mut new=Panel::new(at+1);
        let Some(from)=all[..at].iter().rev().chain(&all[at..]).find(|p|!only_surface(p)) else{return new};
        if self.keep_objects&&!from.sketch.objects.is_empty(){
            new.sketch.objects=from.sketch.objects.clone();
            new.duration=from.duration;
        }
        if self.keep_objects&&(!from.sketch.objects.is_empty()||!from.decor.is_empty()){
            new.camera=from.camera;
            new.decor=from.decor.clone();
            new.still=from.still.clone();
        }else{
            new.camera.ground_line=from.camera.ground_line;
        }
        new
    }
    fn put_case(&mut self,at:usize,new:Panel){
        self.playing=None;
        self.stop_plane();
        self.project.panels.insert(at,new);
        self.renumber();
        self.select_panel(at);
    }
    fn put_still(&mut self,at:usize,title:String,still:Still){
        let mut new=Panel::new(at+1);
        new.title=title;
        new.camera.ground_line=false;
        new.still=Some(still);
        self.put_case(at,new);
        // Ready to be drawn on.
        self.tool=Tool::Pen;
    }
    /// The cases that were never named are called after their place.
    pub(super) fn renumber(&mut self){
        for (i,p) in self.project.panels.iter_mut().enumerate(){
            if p.title.strip_prefix("Case ").is_some_and(|n|!n.is_empty()&&n.bytes().all(|c|c.is_ascii_digit())){p.title=format!("Case {}",i+1);}
        }
    }
    /// Moves a case between two others: `gap` cases will be before that place.
    pub(super) fn move_case(&mut self,from:usize,gap:usize){
        let n=self.project.panels.len();
        if from>=n||gap>n||gap==from||gap==from+1{return}
        self.playing=None;
        self.push_undo();
        self.stop_plane();
        let p=self.project.panels.remove(from);
        let to=if gap>from{gap-1}else{gap};
        self.project.panels.insert(to,p);
        self.renumber();
        self.select_panel(to);
    }
    fn act(&mut self,a:Act){
        match a{
            Act::Select(i)=>{self.playing=None;self.select_panel(i);}
            Act::Insert(at)=>self.insert_case(at),
            Act::Copy(i)=>{self.playing=None;self.select_panel(i);self.duplicate_panel();}
            Act::Remove(i)=>{self.select_panel(i);self.delete_panel();}
            Act::Take(i)=>{self.playing=None;self.select_panel(i);self.case_drag=Some(i);}
        }
    }

    // -------------------------------------------------------- choosing an image

    /// For the surface of a case; the images after the first one get new cases.
    fn choose_still(&mut self,into:usize){
        let (tx,found)=channel();
        self.coming=Some(Coming{into:Some(into),at:into+1,found});
        // The checks don't open windows.
        if cfg!(test){return}
        let ask=move||{
            let ask=rfd::FileDialog::new().set_title("Choisir une image").add_filter("Images",refs::FORMATS);
            let _=tx.send(load(ask.pick_files().unwrap_or_default()));
        };
        if cfg!(target_os="macos"){ask();}else{std::thread::spawn(ask);}
    }
    pub(super) fn read_stills(&mut self,into:Option<usize>,at:usize,paths:Vec<PathBuf>){
        let (tx,found)=channel();
        self.coming=Some(Coming{into,at,found});
        std::thread::spawn(move||{let _=tx.send(load(paths));});
    }
    /// Takes the images once they are there, and the files dropped on the window.
    pub(super) fn receive_stills(&mut self,ctx:&egui::Context){
        let dropped:Vec<PathBuf>=ctx.input(|i|i.raw.dropped_files.iter().map(|f|f.path().to_path_buf()).filter(|p|!p.as_os_str().is_empty()).collect());
        if !dropped.is_empty()&&self.dialog==Dialog::None{
            if self.mode==Mode::Storyboard{self.read_stills(None,self.sel_panel+1,dropped);}
            else{self.say(ctx,"Pour ajouter une image au film, déposez-la dans le storyboard.");}
        }
        let Some(c)=&self.coming else{return};
        let (into,at)=(c.into,c.at);
        let list=match c.found.try_recv(){
            Ok(l)=>l,
            Err(TryRecvError::Empty)=>{ctx.request_repaint_after(std::time::Duration::from_millis(150));return}
            Err(TryRecvError::Disconnected)=>vec![Err("La fenêtre de choix ne s’est pas ouverte. Déposez plutôt le fichier de l’image sur Croquade.".into())],
        };
        self.coming=None;
        let (mut good,mut bad)=(vec![],None);
        for r in list{match r{Ok(p)=>good.push(p),Err(e)=>bad=Some(e)}}
        if !good.is_empty(){
            self.push_undo();
            if let Some(i)=into{
                let (_,pic)=good.remove(0);
                if let Some(p)=self.project.panels.get_mut(i){
                    let first=p.still.as_ref().is_none_or(|s|s.picture.is_none());
                    // The line of the ground would cross it.
                    if first&&p.sketch.objects.is_empty()&&p.decor.is_empty(){p.camera.ground_line=false;}
                    p.still.get_or_insert_with(Still::blank).picture=Some(pic);
                }
            }
            if !good.is_empty(){
                self.mode=Mode::Storyboard;
                let at=at.min(self.project.panels.len());
                for (k,(name,pic)) in good.into_iter().enumerate(){self.put_still(at+k,name,Still::image(pic));}
                if let Some(i)=into{self.select_panel(i);}
            }
        }
        if let Some(e)=bad{self.say(ctx,e);}
    }

    // -------------------------------------------------------- on screen

    pub(super) fn storyboard_strip(&mut self,ui:&mut Ui){
        ui.add_space(4.);
        ui.horizontal(|ui|{
            ui.label(RichText::new("Les cases du storyboard").strong());
            ui.label(RichText::new("— cliquez pour choisir une case, glissez-la pour la déplacer, clic droit pour la supprimer, ✚ pour en insérer une").color(TEXT_SOFT).small());
        });
        let mut act=None;
        ScrollArea::horizontal().id_salt("sb_strip").show(ui,|ui|{
            ui.horizontal_top(|ui|{
                ui.spacing_mut().item_spacing.x=5.;
                let mut places=vec![];
                for (i,p) in self.project.panels.iter().enumerate(){
                    gap(ui,i,&mut act);
                    ui.vertical(|ui|{
                        ui.set_width(170.);
                        places.push(self.case_thumb(ui,i,Vec2::new(170.,96.),&mut act));
                        ui.add(egui::Label::new(RichText::new(&p.title).strong()).truncate());
                        ui.label(RichText::new(format!("{} · {}",fmt_secs(p.duration),shot_name(p))).small().color(TEXT_SOFT));
                    });
                }
                ui.add_space(6.);
                let end=self.project.panels.len();
                if add_card(ui,Vec2::new(120.,96.),"✚\nNouvelle case").on_hover_text("Sa surface (couleur, opacité, image) se règle à droite.\nDes images déposées sur la fenêtre deviennent aussi des cases.").clicked(){act=Some(Act::Insert(end));}
                // In the board view, the big pictures above answer too.
                if self.sb_view==SbView::Draw||self.over(ui){self.drag_case(ui,&places);}
            });
        });
        if let Some(a)=act{self.act(a);}
    }
    fn case_thumb(&self,ui:&mut Ui,i:usize,size:Vec2,act:&mut Option<Act>)->Rect{
        let p=&self.project.panels[i];
        let r=thumb_with(ui,size,i==self.sel_panel,Sense::click_and_drag(),|pa,rect|{
            paint_still(pa,rect,p.still.as_ref());
            paint_set(pa,rect,&p.sketch,&p.camera,&self.project.decor_at(i,None));
            number_badge(pa,rect,&format!("{}",i+1));
            if self.case_drag==Some(i){pa.rect_filled(rect,0.,Color32::from_white_alpha(150));}
        });
        if r.clicked(){*act=Some(Act::Select(i));}
        if r.drag_started_by(egui::PointerButton::Primary){*act=Some(Act::Take(i));}
        r.context_menu(|ui|{
            for (name,a) in [("✚ Nouvelle case avant",Act::Insert(i)),("✚ Nouvelle case après",Act::Insert(i+1)),("⧉ Dupliquer",Act::Copy(i)),("🗑 Supprimer cette case",Act::Remove(i))]{
                if ui.button(name).clicked(){*act=Some(a);ui.close();}
            }
        });
        r.rect
    }
    /// While a case is held: shows where it would go, and puts it there when it is let go.
    fn drag_case(&mut self,ui:&mut Ui,places:&[Rect]){
        let Some(from)=self.case_drag else{return};
        let (pos,down,up,quit)=ui.input(|i|(i.pointer.latest_pos(),i.pointer.primary_down(),i.pointer.primary_released(),i.key_pressed(Key::Escape)));
        let near=pos.and_then(|q|places.iter().enumerate().min_by(|a,b|a.1.distance_to_pos(q).total_cmp(&b.1.distance_to_pos(q))).map(|(i,r)|(i,q.x>r.center().x,q)));
        let Some((i,after,q))=near.filter(|_|(down||up)&&!quit) else{self.case_drag=None;return};
        let gap=i+after as usize;
        if up{
            self.case_drag=None;
            // Let go far away, it stays where it was.
            if places[i].distance_to_pos(q)<140.{self.move_case(from,gap);}
            return
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if gap!=from&&gap!=from+1{
            let x=if after{places[i].max.x+14.}else{places[i].min.x-14.};
            ui.painter().line_segment([Pos2::new(x,places[i].min.y-2.),Pos2::new(x,places[i].max.y+2.)],egui::Stroke::new(5.,ACCENT));
        }
        let p=ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip,egui::Id::unique("case held")));
        let text=p.layout_no_wrap(self.project.panels[from].title.clone(),egui::FontId::proportional(13.),Color32::WHITE);
        let r=Rect::from_min_size(q+Vec2::new(14.,12.),text.size()).expand(6.);
        p.rect_filled(r,5.,ACCENT);
        p.galley(r.min+Vec2::splat(6.),text,Color32::WHITE);
        // Toward a hidden case: the list comes along.
        let c=ui.clip_rect();
        let push=|v:f32,lo:f32,hi:f32|if v<lo+36.{12.}else if v>hi-36.{-12.}else{0.};
        let d=if self.sb_view==SbView::Sheet&&c.contains(q){Vec2::new(0.,push(q.y,c.min.y,c.max.y))}else{Vec2::new(push(q.x,c.min.x,c.max.x),0.)};
        if d!=Vec2::ZERO{ui.scroll_with_delta(d);}
        ui.ctx().request_repaint();
    }
    pub(super) fn sheet_view(&mut self,ui:&mut Ui){
        let mut act=None;
        ScrollArea::vertical().id_salt("sheet").show(ui,|ui|{
            ui.label(RichText::new("Cliquez une case pour la dessiner, glissez son image pour la déplacer, clic droit pour la supprimer ou en insérer une à côté.").small().color(TEXT_SOFT));
            ui.add_space(4.);
            let mut places=vec![];
            ui.horizontal_wrapped(|ui|{
                ui.spacing_mut().item_spacing=Vec2::new(16.,16.);
                for (i,p) in self.project.panels.iter().enumerate(){
                    ui.allocate_ui_with_layout(Vec2::new(300.,330.),Layout::top_down(Align::Min),|ui|{
                        egui::Frame::new().fill(Color32::WHITE).corner_radius(6.).inner_margin(10.).show(ui,|ui|{
                            ui.set_width(280.);
                            ui.set_min_height(300.);
                            ui.spacing_mut().item_spacing=Vec2::new(6.,4.);
                            places.push(self.case_thumb(ui,i,Vec2::new(280.,157.5),&mut act));
                            ui.label(RichText::new(format!("{}. {}",i+1,p.title)).strong());
                            ui.label(RichText::new(format!("{} · {}",shot_name(p),fmt_secs(p.duration))).small().color(TEXT_SOFT));
                            if !p.action.is_empty(){ui.label(&p.action);}
                            if !p.dialogue.is_empty(){ui.label(RichText::new(&p.dialogue).italics().color(TEXT_SOFT));}
                        });
                    });
                }
            });
            // The strip below shows the same cases: it only answers when the pointer is on it.
            if self.over(ui){self.drag_case(ui,&places);}
        });
        if let Some(a)=act{
            let open=matches!(a,Act::Select(_));
            self.act(a);
            if open{self.sb_view=SbView::Draw;}
        }
    }
    fn over(&self,ui:&Ui)->bool{ui.input(|i|i.pointer.latest_pos()).is_some_and(|q|ui.clip_rect().contains(q))}

    /// The surface of the case: its colour and its image, each with its opacity.
    pub(super) fn still_ui(&mut self,ui:&mut Ui){
        let i=self.sel_panel;
        let before=self.project.panels[i].still.clone();
        let mut s=before.clone().unwrap_or_else(Still::blank);
        let waiting=self.coming.is_some();
        let mut ask=false;
        ui.add_space(6.);
        ui.horizontal(|ui|{
            ui.label(RichText::new("Surface de la case").strong()).on_hover_text("Le fond de l’image, sous le dessin, le décor et les modèles");
            if before.is_some()&&ui.small_button("Page blanche").on_hover_text("Retire la couleur et l’image").clicked(){s=Still::blank();}
        });
        ui.spacing_mut().slider_width=90.;
        ui.horizontal(|ui|{
            ui.color_edit_button_srgb(&mut s.color);
            ui.label("Couleur");
        });
        // White on white paper: nothing to see through.
        opacity(ui,&mut s.alpha,s.color!=[255;3]);
        ui.horizontal(|ui|{
            let name=if s.picture.is_some(){"🖼 Changer l’image…"}else{"🖼 Mettre une image…"};
            ask=ui.add_enabled(!waiting,egui::Button::new(name)).on_hover_text("Si vous en choisissez plusieurs, les suivantes deviennent de nouvelles cases").clicked();
            if s.picture.is_some()&&ui.button("Retirer").clicked(){s.picture=None;}
        });
        if s.picture.is_some(){
            opacity(ui,&mut s.picture_alpha,true);
            ui.horizontal_wrapped(|ui|{
                ui.radio_value(&mut s.fill,false,"Image entière");
                ui.radio_value(&mut s.fill,true,"Remplir la case").on_hover_text("Les bords qui dépassent sont coupés");
            });
        }
        if waiting{ui.horizontal(|ui|{ui.spinner();ui.label("Image en attente…");});}
        let now=Some(s).filter(|s|*s!=Still::blank());
        if now!=before{
            if !self.cam_ui_session{self.push_undo();self.cam_ui_session=true;}
            self.project.panels[i].still=now;
            self.dirty=true;
        }
        if ask{self.choose_still(i);}
    }
    /// The buttons that insert a case next to the present one.
    pub(super) fn insert_ui(&mut self,ui:&mut Ui){
        let mut at=None;
        ui.horizontal(|ui|{
            if ui.button("✚ Case avant").on_hover_text("Insère une case avant celle-ci").clicked(){at=Some(self.sel_panel);}
            if ui.button("✚ Case après").on_hover_text("Insère une case après celle-ci").clicked(){at=Some(self.sel_panel+1);}
        });
        if let Some(at)=at{self.insert_case(at);}
    }
}
