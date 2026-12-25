//! The cases of the storyboard: inserting them anywhere, moving them with the pointer, and the
//! flat screens (a colour, an image) that can stand among them.
use super::*;
use crate::still::{Picture,Still,LONGEST};
use std::sync::mpsc::{channel,Receiver,TryRecvError};

/// What can be inserted.
#[derive(Clone,Copy,PartialEq)]
pub(super) enum Kind{Drawn,Color,File}
/// Asked by the person on one of the cases.
enum Act{Select(usize),Insert(usize,Kind),Copy(usize),Remove(usize),Take(usize)}
/// Images being chosen or read: they go in this case, or in new ones from this place on.
pub(super) struct Coming{into:Option<usize>,at:usize,found:Receiver<Vec<Result<(String,Picture),String>>>}

fn load(paths:Vec<PathBuf>)->Vec<Result<(String,Picture),String>>{
    paths.iter().map(|p|{
        let name=p.file_stem().map_or("Image".into(),|s|s.to_string_lossy().chars().take(40).collect());
        Ok((name,Picture::new(refs::read(p,LONGEST)?)?))
    }).collect()
}
/// What kind of case it is, in a few words.
pub(super) fn kind_name(p:&Panel)->&'static str{
    match &p.still{
        Some(s) if s.picture.is_some()=>"Image fixe",
        Some(_)=>"Écran de couleur",
        None=>SHOTS[p.shot.min(SHOTS.len()-1)],
    }
}
/// The flat screen of a case, under everything else.
pub(super) fn paint_still(p:&Painter,rect:Rect,still:Option<&Still>){
    let Some(s)=still else{return};
    let [r,g,b]=s.color;
    p.rect_filled(rect,0.,Color32::from_rgb(r,g,b));
    let Some(pic)=&s.picture else{return};
    let (d,u)=s.place(pic.pixels());
    let to=Rect::from_min_max(rect.lerp_inside(Vec2::new(d[0],d[1])),rect.lerp_inside(Vec2::new(d[2],d[3])));
    p.image(texture(p.ctx(),pic),to,Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3])),Color32::WHITE);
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
fn insert_menu(ui:&mut Ui)->Option<Kind>{
    let mut kind=None;
    for (k,name) in [(Kind::Drawn,"✏ Case à dessiner"),(Kind::Color,"■ Écran de couleur"),(Kind::File,"🖼 Image depuis un fichier…")]{
        if ui.button(name).clicked(){kind=Some(k);ui.close();}
    }
    kind
}
/// The small « + » between two cases.
fn gap(ui:&mut Ui,at:usize,act:&mut Option<Act>){
    let (rect,resp)=ui.allocate_exact_size(Vec2::new(18.,96.),Sense::click());
    let on=resp.hovered()||egui::Popup::is_id_open(ui.ctx(),egui::Popup::default_response_id(&resp));
    let (fill,ink)=if on{(ACCENT,Color32::WHITE)}else{(Color32::from_rgb(226,222,214),TEXT_SOFT)};
    ui.painter().circle_filled(rect.center(),9.,fill);
    ui.painter().text(rect.center(),Align2::CENTER_CENTER,"✚",egui::FontId::proportional(11.),ink);
    let resp=resp.on_hover_text("Insérer ici").on_hover_cursor(egui::CursorIcon::PointingHand);
    egui::Popup::menu(&resp).show(|ui|if let Some(k)=insert_menu(ui){*act=Some(Act::Insert(at,k));});
}

impl App{
    // -------------------------------------------------------- inserting, moving

    #[cfg(test)]
    pub(super) fn add_panel(&mut self){self.insert_case(self.sel_panel+1,Kind::Drawn);}
    pub(super) fn insert_case(&mut self,at:usize,kind:Kind){
        let at=at.min(self.project.panels.len());
        match kind{
            Kind::Drawn=>{
                self.push_undo();
                let new=self.next_to(at);
                self.put_case(at,new);
                self.ready_models();
            }
            Kind::Color=>{
                self.push_undo();
                self.put_still(at,"Écran".into(),Still::plain());
            }
            // Once the image has been chosen.
            Kind::File=>self.choose_still(None,at),
        }
    }
    /// A new case that goes on with the set and the models of the one before.
    fn next_to(&self,at:usize)->Panel{
        let all=&self.project.panels;
        let mut new=Panel::new(at+1);
        let Some(from)=all[..at].iter().rev().chain(&all[at..]).find(|p|p.still.is_none()) else{return new};
        if self.keep_objects&&!from.sketch.objects.is_empty(){
            new.sketch.objects=from.sketch.objects.clone();
            new.duration=from.duration;
        }
        if self.keep_objects&&(!from.sketch.objects.is_empty()||!from.decor.is_empty()){
            new.camera=from.camera;
            new.decor=from.decor.clone();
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
            Act::Insert(at,k)=>self.insert_case(at,k),
            Act::Copy(i)=>{self.playing=None;self.select_panel(i);self.duplicate_panel();}
            Act::Remove(i)=>{self.select_panel(i);self.delete_panel();}
            Act::Take(i)=>{self.playing=None;self.select_panel(i);self.case_drag=Some(i);}
        }
    }

    // -------------------------------------------------------- choosing an image

    fn choose_still(&mut self,into:Option<usize>,at:usize){
        let (tx,found)=channel();
        self.coming=Some(Coming{into,at,found});
        // The checks don't open windows.
        if cfg!(test){return}
        let ask=move||{
            let ask=rfd::FileDialog::new().set_title("Choisir une image").add_filter("Images",refs::FORMATS);
            let paths=if into.is_some(){ask.pick_file().map(|p|vec![p])}else{ask.pick_files()};
            let _=tx.send(load(paths.unwrap_or_default()));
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
                if let Some(s)=self.project.panels.get_mut(i).and_then(|p|p.still.as_mut()){s.picture=Some(pic);}
            }else{
                self.mode=Mode::Storyboard;
                let at=at.min(self.project.panels.len());
                for (k,(name,pic)) in good.into_iter().enumerate(){self.put_still(at+k,name,Still::image(pic));}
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
                        ui.label(RichText::new(format!("{} · {}",fmt_secs(p.duration),kind_name(p))).small().color(TEXT_SOFT));
                    });
                }
                ui.add_space(6.);
                let end=self.project.panels.len();
                let card=add_card(ui,Vec2::new(120.,96.),"✚\nNouvelle case").on_hover_text("À dessiner, de couleur, ou une image de l’ordinateur");
                egui::Popup::menu(&card).show(|ui|if let Some(k)=insert_menu(ui){act=Some(Act::Insert(end,k));});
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
            for (name,a) in [("✚ Nouvelle case avant",Act::Insert(i,Kind::Drawn)),("✚ Nouvelle case après",Act::Insert(i+1,Kind::Drawn)),("⧉ Dupliquer",Act::Copy(i)),("🗑 Supprimer cette case",Act::Remove(i))]{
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
                            ui.label(RichText::new(format!("{} · {}",kind_name(p),fmt_secs(p.duration))).small().color(TEXT_SOFT));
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

    /// What the flat screen of the case shows.
    pub(super) fn still_ui(&mut self,ui:&mut Ui){
        let i=self.sel_panel;
        let before=self.project.panels[i].still.clone();
        let mut now=before.clone();
        let mut on=now.is_some();
        if ui.checkbox(&mut on,"🖼 Écran fixe").on_hover_text("Une couleur ou une image à plat, sous le dessin de la case").changed(){
            now=on.then(Still::plain);
        }
        let waiting=self.coming.is_some();
        let mut ask=false;
        if let Some(s)=&mut now{
            ui.indent("still",|ui|{
                ui.horizontal(|ui|{
                    ui.label(if s.picture.is_some(){"Couleur autour"}else{"Couleur"});
                    ui.color_edit_button_srgb(&mut s.color);
                });
                ui.horizontal(|ui|{
                    let name=if s.picture.is_some(){"Changer l’image…"}else{"Mettre une image…"};
                    ask=ui.add_enabled(!waiting,egui::Button::new(name)).clicked();
                    if s.picture.is_some()&&ui.button("Retirer").clicked(){s.picture=None;}
                });
                if s.picture.is_some(){
                    ui.radio_value(&mut s.fill,false,"Image entière");
                    ui.radio_value(&mut s.fill,true,"Remplir l’écran").on_hover_text("Les bords qui dépassent sont coupés");
                }
                ui.label(RichText::new("Le crayon dessine par-dessus.").small().color(TEXT_SOFT));
            });
        }
        if waiting{ui.horizontal(|ui|{ui.spinner();ui.label("Image en attente…");});}
        if now!=before{
            if !self.cam_ui_session{self.push_undo();self.cam_ui_session=true;}
            let p=&mut self.project.panels[i];
            // The line of the ground would cross it.
            if now.is_some()!=before.is_some(){p.camera.ground_line=now.is_none();}
            p.still=now;
            self.dirty=true;
        }
        if ask{self.choose_still(Some(i),i);}
    }
    /// The buttons that insert a case next to the present one.
    pub(super) fn insert_ui(&mut self,ui:&mut Ui){
        let mut act=None;
        if ui.button("✚ Nouvelle case après celle-ci").clicked(){act=Some((self.sel_panel+1,Kind::Drawn));}
        ui.horizontal(|ui|{
            for (name,at) in [("✚ Insérer avant",self.sel_panel),("✚ Insérer après",self.sel_panel+1)]{
                egui::Popup::menu(&ui.button(name)).show(|ui|if let Some(k)=insert_menu(ui){act=Some((at,k));});
            }
        });
        if let Some((at,k))=act{self.insert_case(at,k);}
    }
}
