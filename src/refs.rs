//! The picture lying under a drawing of the workshop: loading it, placing it, and taking
//! patterns from it. Each view has its own.
use super::*;
use image::RgbaImage;
use std::path::Path;
use std::sync::mpsc::{channel,Receiver,TryRecvError};

/// Longest side kept, in pixels.
const LONGEST:u32=1600;
const UNREADABLE:&str="Cette image n’a pas pu être lue. Formats acceptés : PNG, JPEG, WebP, GIF et BMP.";

#[derive(Clone)]
pub(super) struct RefImage{
    pub(super) img:Arc<RgbaImage>,
    tex:egui::TextureHandle,
    /// Middle and width on the page.
    pub(super) mid:[f32;2],
    pub(super) width:f32,
    pub(super) flip:bool,
    pub(super) opacity:f32,
}
impl RefImage{
    fn new(ctx:&egui::Context,img:Arc<RgbaImage>)->Self{
        let size=[img.width() as usize,img.height() as usize];
        let tex=ctx.load_texture("reference",egui::ColorImage::from_rgba_unmultiplied(size,img.as_raw()),egui::TextureOptions::LINEAR);
        let k=(280./size[0] as f32).min(300./size[1] as f32);
        Self{width:size[0] as f32*k,img,tex,mid:[150.,160.],flip:false,opacity:0.55}
    }
    fn height(&self)->f32{self.width*self.img.height() as f32/self.img.width() as f32}
    /// Left, top, right, bottom on the page.
    pub(super) fn frame(&self)->[f32;4]{
        let (w,h)=(self.width*0.5,self.height()*0.5);
        [self.mid[0]-w,self.mid[1]-h,self.mid[0]+w,self.mid[1]+h]
    }
    pub(super) fn show(&self,p:&Painter,pos:&dyn Fn([f32;2])->Pos2,opacity:f32){
        let [l,t,r,b]=self.frame();
        let (u,v)=if self.flip{(1.,0.)}else{(0.,1.)};
        p.image(self.tex.id(),Rect::from_min_max(pos([l,t]),pos([r,b])),Rect{min:Pos2::new(u,0.),max:Pos2::new(v,1.)},
            Color32::from_white_alpha((opacity*255.) as u8));
    }
}
/// One for each view, then one for each part drawn apart.
pub(super) type Pictures=[Option<RefImage>;2+crate::solid::pieces::MOST];
pub(super) type Stored=[Option<Arc<RgbaImage>>;2+crate::solid::pieces::MOST];
type Found=Result<Option<RgbaImage>,String>;
/// An image being chosen or read, and the view it is for.
pub(super) struct Waiting{view:usize,found:Receiver<Found>}

pub(super) const FORMATS:&[&str]=&["png","jpg","jpeg","webp","gif","bmp","PNG","JPG","JPEG","WEBP","GIF","BMP"];
/// Reads an image, made smaller if a side is longer than `longest`.
pub(super) fn read(path:&Path,longest:u32)->Result<RgbaImage,String>{
    use image::ImageDecoder;
    let bad=|_|UNREADABLE.to_string();
    let mut decoder=image::ImageReader::open(path).map_err(|_|"Ce fichier n’a pas pu être ouvert.".to_string())?
        .with_guessed_format().map_err(|_|UNREADABLE.to_string())?.into_decoder().map_err(bad)?;
    // Photos taken with the phone held upright.
    let turn=decoder.orientation().ok();
    let mut img=image::DynamicImage::from_decoder(decoder).map_err(bad)?;
    if let Some(t)=turn{img.apply_orientation(t);}
    if img.width().max(img.height())>longest{img=img.resize(longest,longest,image::imageops::FilterType::Triangle);}
    Ok(img.to_rgba8())
}

/// Pictures are kept beside the models they were used for.
fn folder()->PathBuf{crate::library::dir().join("References")}

impl SketchPad{
    pub(super) fn waiting(&self)->bool{self.waiting.is_some()}
    /// Lets the person choose a picture, in the window of their system.
    pub(super) fn choose_image(&mut self,ctx:&egui::Context){
        let (tx,found)=channel();
        self.waiting=Some(Waiting{view:self.slot(),found});
        // That window must not open behind the workshop.
        if self.fullscreen{
            self.fullscreen=false;self.full_again=true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        let ctx=ctx.clone();
        let ask=move||{
            let path=rfd::FileDialog::new().set_title("Choisir une image de référence")
                .add_filter("Images",FORMATS).pick_file();
            let _=tx.send(path.map(|p|read(&p,LONGEST)).transpose());
            ctx.request_repaint();
        };
        if cfg!(target_os="macos"){ask();}else{std::thread::spawn(ask);}
    }
    pub(super) fn read_image(&mut self,ctx:&egui::Context,path:PathBuf){
        let (tx,found)=channel();
        self.waiting=Some(Waiting{view:self.slot(),found});
        let ctx=ctx.clone();
        std::thread::spawn(move||{let _=tx.send(read(&path,LONGEST).map(Some));ctx.request_repaint();});
    }
    /// Takes the picture once it is there, or a file dropped on the window.
    pub(super) fn receive_image(&mut self,ctx:&egui::Context){
        if self.tab<2||self.tab==APART{
            let dropped=ctx.input(|i|i.raw.dropped_files.iter().map(|f|f.path().to_path_buf()).find(|p|!p.as_os_str().is_empty()));
            if let Some(p)=dropped{self.read_image(ctx,p);}
        }
        let Some(w)=&self.waiting else{return};
        let view=w.view;
        let found=match w.found.try_recv(){
            Ok(f)=>f,
            Err(TryRecvError::Empty)=>{ctx.request_repaint_after(std::time::Duration::from_millis(150));return}
            // The window of the system could not open.
            Err(TryRecvError::Disconnected)=>Err("La fenêtre de choix ne s’est pas ouverte. Déposez plutôt le fichier de l’image sur la feuille.".into()),
        };
        self.waiting=None;
        if std::mem::take(&mut self.full_again){
            self.fullscreen=true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        match found{
            Ok(None)=>{}
            Ok(Some(img))=>self.put_image(ctx,view,img),
            Err(e)=>self.message=e,
        }
    }
    pub(super) fn put_image(&mut self,ctx:&egui::Context,view:usize,img:RgbaImage){
        self.checkpoint();
        let mut r=RefImage::new(ctx,Arc::new(img));
        if let Some(old)=&self.refs[view]{r.opacity=old.opacity;}
        self.refs[view]=Some(r);
    }
    /// Keeps the pictures with the model of that name.
    pub(super) fn store_images(&mut self,name:&str)->Result<(),String>{
        let (dir,id)=(folder(),crate::library::reference_id(name));
        let list=dir.join(format!("{id}.json"));
        if self.refs.iter().all(|r|r.is_none())&&!list.exists(){return Ok(())}
        let oops=|e:std::io::Error|format!("L’image de référence n’a pas été enregistrée : {e}");
        std::fs::create_dir_all(&dir).map_err(oops)?;
        let known=self.stored.take().filter(|s|s.0==id).map(|s|s.1).unwrap_or_default();
        let mut places=vec![];
        for (v,r) in self.refs.iter().enumerate(){
            let file=dir.join(format!("{id}-{v}.png"));
            match r{
                Some(r)=>{
                    let same=known[v].as_ref().is_some_and(|k|Arc::ptr_eq(k,&r.img))&&file.exists();
                    if !same{r.img.save(&file).map_err(|e|format!("L’image de référence n’a pas été enregistrée : {e}"))?;}
                    places.push(serde_json::json!({"milieu":r.mid,"largeur":r.width,"miroir":r.flip,"opacite":r.opacity}));
                }
                None=>{
                    if file.exists(){std::fs::remove_file(&file).map_err(oops)?;}
                    places.push(serde_json::Value::Null);
                }
            }
        }
        std::fs::write(&list,serde_json::Value::from(places).to_string()).map_err(oops)?;
        self.stored=Some((id,self.refs.each_ref().map(|r|r.as_ref().map(|r|r.img.clone()))));
        Ok(())
    }
    /// Finds the pictures of the model just opened.
    pub(super) fn find_images(&mut self,ctx:&egui::Context){
        self.refs=Default::default();self.stored=None;
        if self.name.trim().is_empty(){return}
        let (dir,id)=(folder(),crate::library::reference_id(&self.name));
        let Some(places)=std::fs::read_to_string(dir.join(format!("{id}.json"))).ok()
            .and_then(|t|serde_json::from_str::<serde_json::Value>(&t).ok()) else{return};
        for v in 0..self.refs.len(){
            let Some(p)=places.get(v).filter(|p|!p.is_null()) else{continue};
            let Ok(img)=read(&dir.join(format!("{id}-{v}.png")),LONGEST) else{continue};
            let mut r=RefImage::new(ctx,Arc::new(img));
            let f=|x:&serde_json::Value|x.as_f64().map(|v|v as f32).filter(|v|v.is_finite());
            if let (Some(x),Some(y))=(f(&p["milieu"][0]),f(&p["milieu"][1])){r.mid=[x,y];}
            if let Some(w)=f(&p["largeur"]){r.width=w.clamp(5.,4000.);}
            if let Some(o)=f(&p["opacite"]){r.opacity=o.clamp(0.05,1.);}
            r.flip=p["miroir"].as_bool().unwrap_or(false);
            self.refs[v]=Some(r);
        }
        self.stored=Some((id,self.refs.each_ref().map(|r|r.as_ref().map(|r|r.img.clone()))));
    }
    /// Moving the picture under the drawing, or framing a pattern on it.
    pub(super) fn image_input(&mut self,ui:&Ui,resp:&Response,painter:&Painter,origin:Pos2,s:f32){
        let sheet=|p:Pos2|{let q=(p-origin)/s;[q.x,q.y]};
        if self.tool==CUT{
            if resp.drag_started(){self.cut=ui.input(|i|i.pointer.press_origin()).map(sheet);}
            let Some(a)=self.cut else{return};
            if let Some(p)=resp.interact_pointer_pos(){self.cut_end=sheet(p);}
            let b=self.cut_end;
            let r=Rect::from_two_pos(origin+Vec2::new(a[0],a[1])*s,origin+Vec2::new(b[0],b[1])*s);
            painter.rect_filled(r,0.,Color32::from_rgba_unmultiplied(232,115,40,40));
            painter.rect_stroke(r,0.,egui::Stroke::new(2.,ACCENT),StrokeKind::Middle);
            if resp.drag_stopped(){
                self.cut=None;
                if let Err(e)=self.take_texture(a,b){self.message=e;}
            }
            return
        }
        if resp.drag_started(){self.checkpoint();}
        let wheel=if resp.hovered(){ui.input(|i|i.smooth_scroll_delta().y)}else{0.};
        let now=ui.input(|i|i.time);
        if wheel!=0.{
            if now-self.wheel_at>0.7{self.checkpoint();}
            self.wheel_at=now;
        }
        let slot=self.slot();
        let Some(r)=&mut self.refs[slot] else{return};
        if resp.dragged(){let d=resp.drag_delta()/s;r.mid[0]+=d.x;r.mid[1]+=d.y;}
        if let (true,Some(p))=(wheel!=0.,resp.hover_pos().map(sheet)){
            // What is under the pointer stays there.
            let k=((wheel*0.0025).exp()*r.width).clamp(20.,3000.)/r.width;
            r.width*=k;
            for a in 0..2{r.mid[a]=p[a]+(r.mid[a]-p[a])*k;}
        }
        let [x,y,z,t]=r.frame();
        painter.rect_stroke(Rect::from_min_max(origin+Vec2::new(x,y)*s,origin+Vec2::new(z,t)*s),0.,egui::Stroke::new(1.5,ACCENT),StrokeKind::Middle);
    }
    /// Page units in one unit of the model, and its origin on the page.
    fn measure(&mut self)->([f32;2],f32){
        if let Some(l)=&self.link{return (l.sheet(self.tab,[0.,0.]),l.scale)}
        let _=self.object();
        let f=*self.frame.get_or_insert([150.,160.,300./7.65]);
        ([if self.tab==0{f[0]}else{150.},f[1]],f[2])
    }
    /// Turns what is framed on the picture into a pattern, ready to be laid on a shape.
    pub(super) fn take_texture(&mut self,a:[f32;2],b:[f32;2])->Result<(),String>{
        let view=self.tab;
        let Some(r)=self.refs[view].clone() else{return Err("Chargez d’abord une image de référence.".into())};
        if self.paint.textures.len()>=crate::texture::MOST{return Err("Ce modèle a déjà beaucoup de textures : supprimez-en une d’abord.".into())}
        let f=r.frame();
        let (w,h)=(f[2]-f[0],f[3]-f[1]);
        let mut cut=[a[0].min(b[0]),a[1].min(b[1]),a[0].max(b[0]),a[1].max(b[1])];
        for k in 0..2{cut[k]=cut[k].max(f[k]);cut[k+2]=cut[k+2].min(f[k+2]);}
        let (iw,ih)=(r.img.width() as f32,r.img.height() as f32);
        let (cw,ch)=(((cut[2]-cut[0])/w*iw).round(),((cut[3]-cut[1])/h*ih).round());
        if cw<4.||ch<4.{return Err("Encadrez une zone de l’image, en glissant d’un coin à l’autre.".into())}
        let left=if r.flip{(f[2]-cut[2])/w*iw}else{(cut[0]-f[0])/w*iw};
        let top=(cut[1]-f[1])/h*ih;
        let mut img=image::imageops::crop_imm(&*r.img,left as u32,top as u32,cw as u32,ch as u32).to_image();
        if r.flip{image::imageops::flip_horizontal_in_place(&mut img);}
        self.checkpoint();
        let (o,k)=self.measure();
        self.paint.textures.push(crate::texture::Texture::new(&img,[(cut[0]-o[0])/k,(o[1]-cut[1])/k],(cut[2]-cut[0])/k));
        self.motif=Some(self.paint.textures.len() as u16-1);
        self.tool=PAINT;self.pen=crate::paint::FILL;self.empty=false;self.picked=None;
        self.message="« Texture prélevée ». Cliquez sur une forme pour l’en recouvrir.".into();
        Ok(())
    }
}

/// The picture of the current view, and what can be done with it.
pub(super) fn panel(ui:&mut Ui,pad:&mut SketchPad){
    let view=pad.slot();
    ui.strong("Image de référence");
    if pad.waiting(){ui.horizontal(|ui|{ui.spinner();ui.label("Image en attente…");});}
    let Some(old)=pad.refs[view].clone() else{
        if matches!(pad.tool,REF|CUT){pad.tool=pad.rest();}
        if ui.add_enabled(!pad.waiting(),egui::Button::new("🖼 Charger une image…")).on_hover_text("Une photo ou un dessin, en fond, pour dessiner par-dessus").clicked(){pad.choose_image(ui.ctx());}
        ui.small("Ou déposez un fichier d’image sur la feuille.");
        return
    };
    let mut r=old.clone();
    let mut gone=false;
    ui.horizontal(|ui|{
        if ui.add_enabled(!pad.waiting(),egui::Button::new("🖼 Changer…")).clicked(){pad.choose_image(ui.ctx());}
        gone=ui.button("Retirer").clicked();
    });
    if gone{
        pad.checkpoint();pad.refs[view]=None;
        if matches!(pad.tool,REF|CUT){pad.tool=pad.rest();}
        return
    }
    ui.scope(|ui|{
        for (tool,name,help) in [(REF,"Placer l’image","Déplacer et agrandir l’image"),(CUT,"Prélever une texture","Encadrer un motif de l’image pour en recouvrir une forme")]{
            if tool==CUT&&view>1{continue}
            if ui.selectable_label(pad.tool==tool,name).on_hover_text(help).clicked(){
                pad.tool=if pad.tool==tool{pad.rest()}else{tool};
                pad.picked=None;pad.message.clear();
            }
        }
    });
    ui.spacing_mut().slider_width=98.;
    if pad.tool==REF{
        let grown=ui.add(egui::Slider::new(&mut r.width,20.0..=1200.).logarithmic(true).show_value(false).text("Taille"));
        if grown.drag_started()||grown.changed()&&!grown.dragged(){pad.checkpoint();}
        if ui.checkbox(&mut r.flip,"Retourner").changed(){pad.checkpoint();}
        ui.small("Glissez l’image pour la déplacer. La molette change sa taille ; Ctrl + molette rapproche la page.");
    }
    if pad.tool==CUT{ui.small("Encadrez un motif sur l’image : pelage, tissu, écorce… Il s’ajoute aux textures de la peinture.");}
    ui.add(egui::Slider::new(&mut r.opacity,0.05..=1.).show_value(false).text("Opacité"));
    pad.refs[view]=Some(r);
}

/// A pattern as a small picture, without any texture of its own.
pub(super) fn swatch(p:&Painter,rect:Rect,t:&crate::texture::Texture){
    let (w,h)=(t.w as f32,t.h as f32);
    let n=[(rect.width()/2.) as usize,(rect.height()/2.) as usize];
    // Fills the square with the middle of the pattern.
    let k=(w/n[0] as f32).min(h/n[1] as f32);
    let mut mesh=egui::Mesh::default();
    for y in 0..n[1]{for x in 0..n[0]{
        let c=t.pixel((((x as f32+0.5-n[0] as f32*0.5)*k+w*0.5) as usize).min(t.w as usize-1),(((y as f32+0.5-n[1] as f32*0.5)*k+h*0.5) as usize).min(t.h as usize-1));
        let d=Vec2::new(rect.width()/n[0] as f32,rect.height()/n[1] as f32);
        mesh.add_colored_rect(Rect::from_min_size(rect.min+Vec2::new(x as f32*d.x,y as f32*d.y),d),Color32::from_rgb(c[0],c[1],c[2]));
    }}
    p.add(egui::Shape::mesh(mesh));
}
