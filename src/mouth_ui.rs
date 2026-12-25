//! The mouth editor of the workshop: a mouth drawn on the face or a jaw that opens, one shape for
//! each sound, and a word to try them out. Also the mouth of a model placed in a case.
use super::*;
use crate::mouth::{self,Laid,Mouth,Trace,HOLE,LINE_ONLY,SOUNDS,TONGUES,TOOTH};
use crate::solid::{bbox,dist,resample};

/// Sheet of the mouth.
pub(super) const MOUTH:usize=5;
const BLUE:Color32=Color32::from_rgb(79,142,201);
const INK:Color32=Color32::from_rgb(39,44,55);
/// Tools of the sheet.
pub(super) const PLACE:u8=0;
pub(super) const DRAW:u8=1;
pub(super) const BEND:u8=2;
/// Taking the place of a mouth already drawn on the model.
pub(super) const TAKE:u8=3;

#[derive(Clone,Copy,PartialEq)]
enum What{Move,Size,Lean,Joint(usize),Low,Most,Push}
pub(super) struct Hold{what:What,from:[f32;2],start:Mouth}
/// State of the editor that does not belong to the model.
pub(super) struct Desk{
    pub(super) tool:u8,
    ink:u8,
    radius:f32,
    hold:Option<Hold>,
    /// Part of the page that is shown: its middle and half its height.
    lens:Option<[f32;3]>,
    pub(super) word:String,
    /// When the word began, and its sounds.
    pub(super) saying:Option<(f64,Vec<u8>)>,
    close:bool,
}
impl Default for Desk{fn default()->Self{Self{tool:PLACE,ink:LINE_ONLY,radius:0.5,hold:None,lens:None,word:"Bonjour".into(),saying:None,close:true}}}

/// The buttons of the sounds; tells which one was chosen.
fn sounds(ui:&mut Ui,now:u8)->Option<u8>{
    let mut chosen=None;
    ui.horizontal_wrapped(|ui|{
        ui.spacing_mut().item_spacing=Vec2::splat(4.);
        for (k,(name,help)) in SOUNDS.iter().enumerate(){
            if ui.selectable_label(now==k as u8,*name).on_hover_text(*help).clicked(){chosen=Some(k as u8);}
        }
    });
    chosen
}
/// The mouth of a model placed in a case.
pub(super) fn talk(ui:&mut Ui,o:&mut Object3D){
    if !mouth::speaks(o){return}
    ui.separator();
    ui.strong("Bouche");
    if let Some(k)=sounds(ui,o.say){mouth::say(o,k);}
    if mouth::articulated(o)&&!o.ink.is_empty(){
        ui.add(egui::Slider::new(&mut o.face.mouth_open,0.0..=1.).text("Ouverture"));
    }
    ui.separator();
}
/// The same on the volume of the workshop, only to try it out.
pub(super) fn try_mouth(ui:&mut Ui,pad:&mut SketchPad){
    if pad.mouth.is_none(){return}
    ui.strong("Bouche");
    if let Some(k)=sounds(ui,pad.sound){pad.sound=k;}
    if pad.tool==PAINT&&pad.mouth.as_ref().is_some_and(|m|m.jaw){ui.small("La mâchoire reprend la pose du dessin pendant que vous peignez.");}
}

/// A mouth on the page or on a card.
fn show_laid(p:&Painter,m:&Mouth,l:&Laid,to:&dyn Fn([f32;2])->Pos2,width:f32){
    for (ring,ink) in &l.flats{
        let [r,g,b,_]=m.color(*ink);
        let color=Color32::from_rgb(r,g,b);
        let mut mesh=egui::Mesh::default();
        for c in mouth::cells(ring,24){
            let at=mesh.vertices.len() as u32;
            for q in c{mesh.colored_vertex(to(q),color);}
            mesh.add_triangle(at,at+1,at+2);mesh.add_triangle(at,at+2,at+3);
        }
        p.add(mesh);
    }
    for line in &l.lines{p.line(line.iter().map(|q|to(*q)).collect(),egui::Stroke::new(width,INK));}
}
/// The jaw as it is for one sound: `line` goes from the lips to the hinge, heights counted down.
fn lowered(line:&[[f32;2]],angle:f32)->Vec<[f32;2]>{
    let Some(&h)=line.last() else{return vec![]};
    let (s,c)=(if line[0][0]<h[0]{-angle}else{angle}).sin_cos();
    line.iter().map(|p|{let d=[p[0]-h[0],p[1]-h[1]];[h[0]+d[0]*c-d[1]*s,h[1]+d[0]*s+d[1]*c]}).collect()
}
fn show_jaw(p:&Painter,m:&Mouth,line:&[[f32;2]],open:f32,to:&dyn Fn([f32;2])->Pos2,width:f32){
    if line.len()<2{return}
    let (top,low)=(resample(&crate::solid::pieces::flow(line),24),resample(&crate::solid::pieces::flow(&lowered(line,m.widest()*open)),24));
    let color=|k:u8|{let [r,g,b,_]=m.color(k);Color32::from_rgb(r,g,b)};
    if open>0.02{
        let mut mesh=egui::Mesh::default();
        for (a,b) in top.iter().zip(&low){mesh.colored_vertex(to(*a),color(HOLE));mesh.colored_vertex(to(*b),color(HOLE));}
        for i in 0..23{let i=i*2;mesh.add_triangle(i,i+1,i+2);mesh.add_triangle(i+1,i+3,i+2);}
        p.add(mesh);
        let reach=dist(line[0],line[line.len()-1]);
        for (l,sign) in [(&top,1.),(&low,-1.)]{for k in 0..m.fangs{
            let f=0.03+0.76/m.fangs as f32*(k as f32+if sign>0.{0.25}else{0.75});
            let q=l[((f*23.) as usize).min(23)];
            let (w,h)=(0.3/m.fangs as f32*reach,(m.bite*reach*0.26*(1.-0.45*f)).min(open*m.widest()*reach*(1.-f)*0.8)*sign);
            p.add(egui::Shape::convex_polygon(vec![to([q[0]-w,q[1]]),to([q[0]+w,q[1]]),to([q[0],q[1]+h])],color(TOOTH),egui::Stroke::new(0.7,INK)));
        }}
        p.line(low.iter().map(|q|to(*q)).collect(),egui::Stroke::new(width,INK));
    }
    p.line(top.iter().map(|q|to(*q)).collect(),egui::Stroke::new(width,INK));
}

impl SketchPad{
    /// Middle and scale of the main drawing.
    fn main_frame(&self)->Option<[f32;3]>{
        if let Some(l)=&self.link{let c=l.sheet(0,[0.,0.]);return Some([c[0],c[1],l.scale])}
        if self.views[0].iter().flatten().next().is_none(){return None}
        let [l,t,r,b]=crate::sketch::bounds(&self.views[0]);
        Some([(l+r)*0.5,(t+b)*0.5,(b-t)/7.65])
    }
    pub(super) fn mouth_for(&self)->Option<Mouth>{
        let mut m=self.mouth.clone()?;
        // The outline may have changed since the mouth was placed on it.
        if !m.low.is_empty()&&!m.measure(&self.views[0],true){m.low.clear();m.drawn=0.;}
        Some(m.to_model(self.main_frame()?))
    }
    /// The edge of the upper jaw, from the lips to the hinge.
    pub(super) fn upper(&self,m:&Mouth)->Vec<[f32;2]>{
        mouth::Notch::find(&self.views[0],m).map_or_else(||m.line.clone(),|n|resample(n.top(),12))
    }
    /// The model comes with a jaw of its own.
    fn own_jaw(&self)->bool{self.link.is_some()&&self.model().is_some_and(|t|t.jaw.is_some())}
    /// Why this model cannot have a jaw, if so.
    pub(super) fn no_jaw(&self)->Option<&'static str>{
        if self.own_jaw()||self.link.is_none()&&self.side.is_some(){None}
        else if self.link.is_some(){Some("Ce modèle vient de la bibliothèque et sa tête est d’un seul bloc. Une mâchoire s’ajoute aux modèles que vous dessinez de profil.")}
        else{Some("Une mâchoire s’ouvre de profil : choisissez « Profil » comme dessin principal dans la première vue.")}
    }
    pub(super) fn show_mouth(&mut self){
        if self.preview.is_none(){self.angle=if self.sideways(){0.45}else{-0.35};self.pitch=0.;}
        self.tab=MOUTH;self.picked=None;self.above=None;self.pull=None;self.message.clear();
        if self.tool!=PAINT{self.tool=self.rest();}else{self.tool=MODIFY;}
        self.desk.tool=PLACE;self.desk.hold=None;self.desk.lens=None;self.desk.saying=None;
        self.sound=if self.mouth.is_some(){3}else{0};
    }
    /// Lines of a library model that already draw its mouth.
    fn own_mouth(&self)->Vec<usize>{
        let (Some(l),Some(b),Some(t))=(&self.link,&self.base,self.model()) else{return vec![]};
        if t.mouth.is_none()||b.blank_face{return vec![]}
        let ink=obj3d::face_ink(b);
        let mut out=vec![];
        for line in ink.iter().rev().take(2).rev(){
            let own:Vec<_>=line.iter().map(|p|l.sheet(0,*p)).collect();
            let near=|v:&Vec<[f32;2]>|v.len()>1&&dist(v[0],own[0])<2.&&dist(v[v.len()-1],own[own.len()-1])<2.;
            out.extend((0..self.views[0].len()).find(|&i|l.piece_of(0,i).is_none()&&!out.contains(&i)&&near(&self.views[0][i])));
        }
        out
    }
    /// Base and top of the head on the main drawing.
    pub(super) fn head_spots(&self)->Option<[[f32;2];2]>{
        if self.anatomy.free()&&self.link.is_none(){return self.anatomy.skull().map(|b|self.anatomy.ends(b))}
        if self.anatomy.active()&&self.link.is_none(){return Some([self.anatomy.points[3],self.anatomy.points[16]])}
        let (l,h)=(self.link.as_ref()?,self.model()?.bone_index("Tête")?);
        // The largest shape carried by the head.
        l.pieces.iter().filter(|p|p.bone==h).filter_map(|p|self.views[0].get(p.lines[0]?)).map(|l|bbox(l))
            .max_by(|a,b|((a[2]-a[0])*(a[3]-a[1])).total_cmp(&((b[2]-b[0])*(b[3]-b[1]))))
            .map(|b|{let x=(b[0]+b[2])*0.5;[[x,b[3]],[x,b[1]]]})
    }
    pub(super) fn add_mouth(&mut self,jaw:bool){
        if jaw&&self.no_jaw().is_some()||self.views[0].is_empty(){return}
        let mut m=self.mouth.clone().filter(|m|m.jaw==jaw).unwrap_or_else(||Mouth::new(jaw));
        // Colours chosen for the other kind are kept.
        if let Some(old)=&self.mouth{m.colors=old.colors;}
        mouth::settle(&mut m,&self.views[0],self.head_spots(),self.sideways());
        if jaw&&self.own_jaw(){m.line.clear();}
        let mut old=if self.link.is_some(){if jaw{vec![]}else{self.own_mouth()}}else{self.drawn_mouth(&m).into_iter().collect()};
        if old.is_empty(){self.checkpoint();self.mouth=Some(m);}
        else{
            let first=self.views[0][old[0]].clone();
            old.sort_unstable();
            for (k,i) in old.into_iter().rev().enumerate(){self.drop_drawn(i);if k>0{self.undo.pop();}}
            onto(&mut m,&first);
            self.mouth=Some(m);
        }
        let taken=self.undo.last().is_some_and(|d|d.views[0].len()!=self.views[0].len());
        self.show_mouth();
        if taken{self.message="La bouche déjà dessinée a été remplacée par celle-ci. « Annuler » la rend.".into();}
    }
    /// A line of the person's drawing that looks like a closed mouth, where one is expected.
    fn drawn_mouth(&self,m:&Mouth)->Option<usize>{
        let (spot,reach)=if m.line.len()>1&&m.half{let l=resample(&m.line,5);([(l[1][0]+l[2][0])*0.5,(l[1][1]+l[2][1])*0.5],dist(m.line[0],m.line[m.line.len()-1]))}else{(m.at,m.size*1.6)};
        self.views[0].iter().enumerate().filter_map(|(i,l)|{
            if l.len()<2||self.views[0].len()<2{return None}
            let b=bbox(l);
            let (w,h)=(b[2]-b[0],b[3]-b[1]);
            let long:f32=l.windows(2).map(|w|dist(w[0],w[1])).sum();
            // Flat, open, drawn in one go from side to side.
            if w<h*1.8||w<reach*0.2||w>reach*2.2||long>w*1.4||dist(l[0],l[l.len()-1])<w*0.8{return None}
            let away=dist([(b[0]+b[2])*0.5,(b[1]+b[3])*0.5],spot);
            (away<reach*0.6).then_some((i,away))
        }).min_by(|a,b|a.1.total_cmp(&b.1)).map(|v|v.0)
    }
    fn drop_drawn(&mut self,i:usize){
        let tab=std::mem::replace(&mut self.tab,0);
        self.picked=Some(i);
        self.remove_picked();
        self.tab=tab;
    }
    /// A line of the drawing becomes the mouth.
    fn take(&mut self,i:usize){
        let line=self.views[0][i].clone();
        if line.len()<2||self.views[0].len()<2{return}
        self.drop_drawn(i);
        if let Some(m)=&mut self.mouth{onto(m,&line);}
        self.desk.tool=PLACE;self.desk.lens=None;
    }
    /// A shape of the main drawing was moved: the mouth on it goes along.
    pub(super) fn follow_mouth(&mut self,ring:&[[f32;2]],f:&dyn Fn([f32;2])->[f32;2]){
        let Some(m)=&mut self.mouth else{return};
        let spot=if m.jaw&&m.line.len()>1{let l=resample(&m.line,3);l[1]}else{m.at};
        if !mouth::inside(ring,spot){return}
        let (a,b)=(m.place([-1.,0.],true),m.place([1.,0.],true));
        let (p,q)=(f(a),f(b));
        // Turned upside down by a mirror, it stays upright.
        m.size=(dist(p,q)*0.5).max(1.);
        m.at=f(m.at);
        for q in m.line.iter_mut().chain(&mut m.low){*q=f(*q);}
    }
    /// The mouth on the main drawing.
    pub(super) fn draw_mouth(&self,painter:&Painter,pos:&dyn Fn([f32;2])->Pos2){
        let Some(m)=&self.mouth else{return};
        if m.jaw{if m.low.is_empty(){show_jaw(painter,m,&m.line,0.,pos,2.);}}
        else{show_laid(painter,m,&m.form(0).laid(m.half),&|p|pos(m.place(p,true)),2.);}
    }
    /// The sound shown now, the one before it and how far it is from one to the other.
    fn spoken(&mut self,ui:&Ui)->(u8,u8,f32){
        let Some((start,list))=&self.desk.saying else{return (self.sound,self.sound,1.)};
        let mut t=ui.input(|i|i.time)-start;
        let mut last=0;
        for &k in list{
            let d=mouth::lasts(k);
            if t<d{ui.ctx().request_repaint();return (k,last,(t/0.07).clamp(0.,1.) as f32)}
            t-=d;last=k;
        }
        self.desk.saying=None;
        (self.sound,self.sound,1.)
    }
    pub(super) fn speak(&mut self,now:f64){
        let list=mouth::spell(&self.desk.word);
        if !list.is_empty(){self.desk.saying=Some((now,list));}
    }
    /// The sheet of the mouth: its place on the drawing, the model in space and the sounds.
    pub(super) fn draw_mouth_sheet(&mut self,ui:&mut Ui){
        let r=ui.available_rect_before_wrap();
        ui.painter().rect_filled(r,0.,Color32::WHITE);
        if self.mouth.is_none(){return self.no_mouth(ui,r)}
        let spoken=self.spoken(ui);
        let cards=Rect::from_min_max(Pos2::new(r.left(),r.bottom()-124.),r.max);
        let split=r.left()+r.width()*0.54;
        let (left,right)=(Rect::from_min_max(r.min,Pos2::new(split,cards.top())),Rect::from_min_max(Pos2::new(split,r.top()),Pos2::new(r.right(),cards.top())));
        self.page(ui,left,spoken.0);
        self.live_view(ui,right,spoken);
        self.cards(ui,cards,spoken.0);
        ui.painter().vline(split,left.y_range(),egui::Stroke::new(1.,Color32::from_gray(215)));
        ui.painter().hline(r.x_range(),cards.top(),egui::Stroke::new(1.,Color32::from_gray(215)));
    }
    fn no_mouth(&mut self,ui:&mut Ui,r:Rect){
        let text=if self.views[0].is_empty(){"Dessinez d’abord le modèle dans la première vue."}
            else{"Ce modèle n’a pas encore de bouche.\nChoisissez à gauche : une bouche dessinée sur le visage, ou une mâchoire qui s’ouvre."};
        let lines:Vec<Stroke>=self.views[0].iter().map(|l|Stroke{pts:l.clone(),color:[150,150,158,255],width:1.6}).collect();
        paint_fit(&ui.painter_at(r),r.shrink2(Vec2::new(60.,90.)),&lines);
        ui.painter().text(r.center_top()+Vec2::new(0.,24.),Align2::CENTER_TOP,text,egui::FontId::proportional(16.),TEXT_SOFT);
    }
    fn lens(&mut self)->[f32;3]{
        if let Some(l)=self.desk.lens{return l}
        let mut l=[150.,160.,165.];
        if let Some(m)=self.mouth.as_ref().filter(|m|!m.jaw||m.line.len()>1){
            let b=if m.jaw{bbox(&m.line.iter().chain(&m.low).copied().collect::<Vec<_>>())}else{[m.at[0]-m.size*if m.half{1.6}else{1.2},m.at[1]-m.size,m.at[0]+m.size*if m.half{0.4}else{1.2},m.at[1]+m.size]};
            let half=(b[2]-b[0]).max(b[3]-b[1])*0.5;
            l=[(b[0]+b[2])*0.5,(b[1]+b[3])*0.5,(half*2.4).clamp(6.,165.)];
        }
        self.desk.lens=Some(l);l
    }
    fn page(&mut self,ui:&mut Ui,r:Rect,sound:u8){
        let resp=ui.interact(r,ui.scope_id().with("mouth_page"),Sense::click_and_drag());
        let painter=ui.painter_at(r);
        let mut lens=self.lens();
        let scale=|l:[f32;3]|r.height().min(r.width())*0.5/l[2];
        if let Some(h)=resp.hover_pos(){
            let wheel=ui.input(|i|i.smooth_scroll_delta.y);
            if wheel!=0.{
                let at=|l:[f32;3]|[l[0]+(h.x-r.center().x)/scale(l),l[1]+(h.y-r.center().y)/scale(l)];
                let was=at(lens);
                lens[2]=(lens[2]*(-wheel*0.0025).exp()).clamp(4.,200.);
                let now=at(lens);
                lens=[lens[0]+was[0]-now[0],lens[1]+was[1]-now[1],lens[2]];
                self.desk.lens=Some(lens);
            }
        }
        let s=scale(lens);
        let pos=|p:[f32;2]|r.center()+Vec2::new(p[0]-lens[0],p[1]-lens[1])*s;
        let page=|p:Pos2|[lens[0]+(p.x-r.center().x)/s,lens[1]+(p.y-r.center().y)/s];
        // The background moves with the other buttons.
        if resp.dragged()&&!resp.dragged_by(egui::PointerButton::Primary){
            let d=resp.drag_delta()/s;
            self.desk.lens=Some([lens[0]-d.x,lens[1]-d.y,lens[2]]);
        }
        let over=resp.hover_pos().filter(|_|self.desk.tool==TAKE).and_then(|p|closest(&self.views[0],&|_|false,page(p),9./s));
        for (i,l) in self.views[0].iter().enumerate(){
            let far=self.link.as_ref().is_some_and(|k|k.piece_of(0,i).is_some_and(|p|k.pieces[p].far));
            let (c,w)=if over==Some(i){(ACCENT,3.4)}else if far{(Color32::from_gray(215),1.2)}else{(Color32::from_gray(135),1.7)};
            painter.line(l.iter().map(|p|pos(*p)).collect(),egui::Stroke::new(w,c));
        }
        let Some(m)=self.mouth.clone() else{return};
        let f=m.form(sound);
        let press=ui.input(|i|i.pointer.press_origin()).map(page);
        let at=resp.interact_pointer_pos().map(page);
        let begin=resp.drag_started_by(egui::PointerButton::Primary);
        let mut cursor=egui::CursorIcon::Default;
        let upper=if m.jaw{self.upper(&m)}else{vec![]};
        if m.jaw{show_jaw(&painter,&m,&upper,f.open,&pos,2.4);}
        else{show_laid(&painter,&m,&f.laid(m.half),&|p|pos(m.place(p,true)),2.4);}
        // The handles of the mouth.
        let mut handles:Vec<(What,[f32;2],&str)>=vec![];
        if self.desk.tool==PLACE{
            if m.jaw{
                let n=m.line.len();
                if n>1{
                    let open=!m.low.is_empty();
                    handles.push((What::Most,lowered(&m.line,m.widest())[0],"Ouverture maximale"));
                    if let Some(p)=m.low.first(){handles.push((What::Low,*p,"Lèvre du bas"));}
                    for (k,p) in m.line.iter().enumerate(){handles.push((What::Joint(k),*p,if k==0{if open{"Lèvre du haut"}else{"Lèvres"}}else if k+1==n{"Articulation"}else{""}));}
                    let wide:Vec<Pos2>=(0..=16).map(|k|pos(lowered(&m.line,m.widest()*k as f32/16.)[0])).collect();
                    painter.line(wide,egui::Stroke::new(1.4,BLUE.gamma_multiply(0.6)));
                }
            }else{
                let (side,top)=if m.half{(-1.4,[-0.7,1.35])}else{(1.,[0.,1.35])};
                handles.push((What::Lean,m.place(top,true),"Pencher"));
                handles.push((What::Size,m.place([side,0.],true),"Taille"));
                if !m.half{handles.push((What::Size,m.place([-1.,0.],true),"Taille"));}
                painter.line_segment([pos(m.place([top[0],0.],true)),pos(m.place(top,true))],egui::Stroke::new(1.2,BLUE.gamma_multiply(0.6)));
            }
            let near=|p:[f32;2]|handles.iter().map(|h|(h.0,dist(h.1,p))).filter(|v|v.1<14./s).min_by(|a,b|a.1.total_cmp(&b.1)).map(|v|v.0);
            let body=|p:[f32;2]|{
                if m.jaw{m.line.len()>1&&m.low.is_empty()&&resample(&m.line,40).iter().any(|q|dist(*q,p)<12./s)}
                else{let q=m.lift(p);let x=if m.half{q[0]+0.7}else{q[0]};x.abs()<1.1&&q[1].abs()<0.95}
            };
            if let (true,Some(p))=(begin,press){
                if let Some(what)=near(p).or_else(||body(p).then_some(What::Move)){
                    self.checkpoint();
                    self.desk.hold=Some(Hold{what,from:p,start:m.clone()});
                }
            }
            let hover=resp.hover_pos().map(page);
            let what=self.desk.hold.as_ref().map(|h|h.what).or_else(||hover.and_then(near));
            for (w,p,name) in &handles{
                let on=what==Some(*w);
                let r=if on{8.}else{6.};
                painter.circle_filled(pos(*p),r,Color32::WHITE);
                painter.circle_stroke(pos(*p),r,egui::Stroke::new(2.2,if matches!(w,What::Joint(k) if k+1==m.line.len()){ACCENT}else{BLUE}));
                if on||matches!(w,What::Joint(_)|What::Most|What::Low){painter.text(pos(*p)+Vec2::new(0.,-12.),Align2::CENTER_BOTTOM,*name,egui::FontId::proportional(14.),TEXT_SOFT);}
            }
            cursor=if self.desk.hold.is_some(){egui::CursorIcon::Grabbing}else if what.is_some()||hover.is_some_and(body){egui::CursorIcon::Grab}else{egui::CursorIcon::Default};
        }else if self.desk.tool==TAKE{
            cursor=egui::CursorIcon::PointingHand;
            if let (true,Some(i))=(resp.clicked(),over){self.take(i);return}
        }else if self.desk.tool==DRAW&&!m.jaw{
            cursor=egui::CursorIcon::Crosshair;
            let (ink,k)=(self.desk.ink,sound as usize);
            if let (true,Some(p))=(begin,press){
                self.checkpoint();
                if let Some(f)=self.mouth.as_mut().and_then(|m|m.forms.get_mut(k)){f.lines.push(Trace{ink,pts:vec![m.lift(p)]});}
            }
            if let (true,Some(p))=(resp.dragged_by(egui::PointerButton::Primary),at){
                let q=m.lift(p);
                if let Some(t)=self.mouth.as_mut().and_then(|m|m.forms.get_mut(k)?.lines.last_mut()){
                    if t.pts.last().is_none_or(|l|dist(*l,q)*m.size*s>1.5){t.pts.push(q);}
                }
            }
            if resp.drag_stopped(){
                // A dot is not a line.
                if let Some(f)=self.mouth.as_mut().and_then(|m|m.forms.get_mut(k)){f.lines.retain(|t|t.pts.len()>2);}
            }
        }else if self.desk.tool==BEND&&!m.jaw{
            if let (true,Some(p))=(begin,press){
                self.checkpoint();
                let mut start=m.clone();
                if let Some(f)=start.forms.get_mut(sound as usize){f.to_hand(m.half);}
                self.desk.hold=Some(Hold{what:What::Push,from:p,start});
            }
            if let Some(p)=resp.hover_pos(){painter.circle_stroke(p,self.desk.radius*m.size*s,egui::Stroke::new(1.,ACCENT));}
        }
        if let (true,Some(p),Some(h))=(resp.dragged_by(egui::PointerButton::Primary),at,&self.desk.hold){
            let mut m=pulled(h,p,self.desk.radius,sound);
            // On an open mouth, the points slide along the outline, and stay in order.
            if m.low.is_empty()||matches!(h.what,What::Most)||mouth::stick(&mut m,&self.views[0]){self.mouth=Some(m);}
        }
        if resp.drag_stopped()&&self.desk.hold.take().is_some(){
            // Pulled out of sight, it is looked for again.
            let spot=self.mouth.as_ref().map(|m|if m.jaw&&m.line.len()>1{m.line[0]}else{m.at});
            if spot.is_some_and(|p|!r.shrink(30.).contains(pos(p))){self.desk.lens=None;}
        }
        if !r.is_negative(){
            let help=match self.desk.tool{
                PLACE if m.jaw&&m.line.is_empty()=>"Ce modèle a déjà sa mâchoire : réglez seulement son ouverture pour chaque son.",
                PLACE if !m.low.is_empty()=>"Gueule dessinée ouverte : Croquade la referme et la rouvre pour chaque son.\nGlissez les ronds le long du dessin : les deux lèvres et l’articulation.",
                PLACE if m.jaw=>"Glissez les ronds : la ligne de la bouche va des lèvres à l’articulation.\nEn bas, l’ouverture la plus grande.",
                PLACE=>"Glissez la bouche pour la placer, les ronds pour sa taille et son inclinaison.",
                DRAW=>if f.lines.is_empty(){"Dessinez la bouche de ce son : le premier trait remplace la forme actuelle."}else{"Un contour fermé se colorie ; un trait simple reste un trait."},
                BEND=>"Tirez la bouche pour la déformer.",
                _=>"Cliquez sur la bouche déjà dessinée : la nouvelle prend sa place.",
            };
            say_on(&painter,r,help);
        }
        resp.on_hover_cursor(cursor);
    }
    /// The model in space, as it speaks.
    fn live_view(&mut self,ui:&mut Ui,r:Rect,(sound,last,f):(u8,u8,f32)){
        let resp=ui.interact(r,ui.scope_id().with("mouth_volume"),Sense::click_and_drag());
        if resp.dragged(){
            self.angle+=resp.drag_delta().x*0.012;
            self.pitch=(self.pitch+resp.drag_delta().y*0.012).clamp(-1.5,1.5);
        }
        let painter=ui.painter_at(r);
        let note=|text:&str|{painter.text(r.center(),Align2::CENTER_CENTER,text,egui::FontId::proportional(15.),TEXT_SOFT);};
        // While a line of the mouth is being placed, the volume waits for the end of the move.
        let model=if self.desk.hold.is_some()&&self.preview.is_some(){self.preview.clone()}else{self.object().ok()};
        let Some(mut o)=model else{return note("Complétez d’abord le dessin principal.")};
        self.preview=Some(o.clone());
        o.rot=[self.angle,self.pitch,0.];
        o.stretch[2]=self.depth;o.roundness=self.roundness;o.profile_strength=Some(self.strength);o.depth_zones=self.zones;o.brush=self.brush;
        o.folded=true;
        mouth::say(&mut o,sound);
        if let Some(m)=&o.mouth{let (a,b)=(m.form(last).open,m.form(sound).open);o.face.mouth_open=a+(b-a)*f;}
        let cam=obj3d::Camera::default();
        if let Some(l)=&o.link{o.width=o.width*o.size/l.scale*0.34;}
        let mut lines=obj3d::strokes(std::slice::from_ref(&o),&cam).to_vec();
        let mut fit=fit_in(r.shrink(24.),&lines);
        if let (true,Some(m))=(self.desk.close,&o.mouth){
            let (spot,wide)=if m.jaw&&m.line.len()>1{
                let (lips,hinge)=(m.low.first().copied().unwrap_or(m.line[0]),m.line[m.line.len()-1]);
                (if m.low.is_empty(){m.line[m.line.len()/2]}else{[(lips[0]+hinge[0])*0.5,(m.line[0][1]+hinge[1])*0.5]},dist(m.line[0],hinge).max(dist(lips,hinge))*1.35)
            }
                else if m.jaw{([f32::NAN;2],0.)}else{(m.place(if m.half{[-0.7,0.]}else{[0.;2]},false),m.size*3.2)};
            if let Some((c,k))=Some(spot).filter(|s|s[0].is_finite()).and_then(|s|{let v=crate::paint::view(&o,&cam)?;Some((v.spot(s)?,v.scale))}){
                let s=r.width().min(r.height())*0.5/(wide*k).max(1.);
                let s=fit.map_or(s,|f|s.min(f.1*3.5));
                if fit.is_none_or(|f|s>f.1){
                    // The same pen, closer.
                    if let Some(f)=fit{for l in lines.iter_mut().filter(|l|l.width>0.&&l.color==o.color){l.width*=(f.1/s).powf(0.8);}}
                    fit=Some((r.center()-Vec2::new(c[0],c[1])*s,s));}
            }
        }
        if let Some((off,s))=fit{draw_fit(&painter,off,s,&lines);}
        say_on(&painter,r,&format!("{}   —   glissez pour tourner",SOUNDS[sound as usize].0));
        let corner=Rect::from_min_size(r.right_top()+Vec2::new(-156.,8.),Vec2::new(148.,24.));
        painter.rect_filled(corner.expand(3.),5.,Color32::from_white_alpha(225));
        ui.put(Rect::from_min_size(r.right_top()+Vec2::new(-156.,8.),Vec2::new(148.,24.)),egui::Checkbox::new(&mut self.desk.close,"Vue rapprochée"));
        resp.on_hover_cursor(egui::CursorIcon::Grab);
    }
    /// One card for each sound.
    fn cards(&mut self,ui:&mut Ui,r:Rect,shown:u8){
        let Some(m)=self.mouth.clone() else{return};
        let n=SOUNDS.len();
        let gap=6.;
        // The person's own mouth, as wide open as it gets, fits in a card.
        let upper=if m.jaw{if m.line.len()>1{self.upper(&m)}else{vec![[1.,0.02],[0.66,0.],[0.33,0.03],[0.,0.12]]}}else{vec![]};
        let whole=bbox(&upper.iter().copied().chain(lowered(&upper,m.widest())).collect::<Vec<_>>());
        let w=(r.width()-gap*(n+1) as f32)/n as f32;
        for (k,(name,help)) in SOUNDS.iter().enumerate(){
            let c=Rect::from_min_size(Pos2::new(r.left()+gap+(w+gap)*k as f32,r.top()+8.),Vec2::new(w,r.height()-16.));
            let resp=ui.interact(c,ui.scope_id().with(("sound",k)),Sense::click());
            let on=shown==k as u8;
            let p=ui.painter_at(c.expand(2.));
            p.rect_filled(c,8.,if on{ACCENT_SOFT}else{Color32::WHITE});
            p.rect_stroke(c,8.,egui::Stroke::new(if on{2.}else{1.},if on||resp.hovered(){ACCENT}else{Color32::from_gray(205)}),StrokeKind::Inside);
            let show=Rect::from_min_max(c.min+Vec2::new(8.,8.),c.max-Vec2::new(8.,28.));
            let f=m.form(k as u8);
            if m.jaw{
                let s=(show.width()/(whole[2]-whole[0]).max(0.01)).min(show.height()/(whole[3]-whole[1]).max(0.01));
                show_jaw(&p,&m,&upper,f.open,&|q|show.center()+Vec2::new(q[0]-(whole[0]+whole[2])*0.5,q[1]-(whole[1]+whole[3])*0.5)*s,1.6);
            }else{
                let s=(show.width()/2.5).min(show.height()/1.45);
                let (dx,dy)=(if m.half{0.7}else{0.},0.15);
                show_laid(&p,&m,&f.laid(m.half),&|q|show.center()+Vec2::new(q[0]+dx,-q[1]-dy)*s,1.6);
            }
            p.text(c.center_bottom()-Vec2::new(0.,6.),Align2::CENTER_BOTTOM,*name,egui::FontId::proportional(14.),INK);
            if resp.on_hover_text(*help).on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){self.sound=k as u8;self.desk.saying=None;}
        }
    }
}
/// A few words over a drawing.
fn say_on(p:&Painter,r:Rect,text:&str){
    let g=p.layout_no_wrap(text.into(),egui::FontId::proportional(15.),TEXT_SOFT);
    let at=r.left_top()+Vec2::new(16.,12.);
    p.rect_filled(Rect::from_min_size(at,g.size()).expand(4.),5.,Color32::from_white_alpha(225));
    p.galley(at,g,TEXT_SOFT);
}
/// The mouth takes the place of a line of the drawing.
fn onto(m:&mut Mouth,line:&[[f32;2]]){
    if m.jaw{
        m.low.clear();m.drawn=0.;
        let mut l=resample(line,4);
        if l[0][0]<l[3][0]{l.reverse();}
        let hinge=m.line.last().copied().unwrap_or(l[3]);
        // A short line only shows the lips: the hinge stays where it was.
        if m.line.len()>1&&dist(l[0],l[3])<0.6*dist(m.line[0],hinge){
            let mid=|f:f32|[l[3][0]+(hinge[0]-l[3][0])*f,l[3][1]+(hinge[1]-l[3][1])*f];
            l=vec![l[0],l[3],mid(0.5),hinge];
        }
        m.line=l;
        return
    }
    let b=bbox(line);
    let l=resample(line,9);
    let ends=(l[0][1]+l[8][1])*0.5;
    let wide=m.forms.first().map_or(0.8,|f|f.wide).max(0.2);
    let size=(b[2]-b[0])*if m.half{1.}else{0.5}/wide/if m.half{1.4}else{1.};
    m.size=size.max(if m.half{m.size*0.75}else{2.});
    m.lean=0.;
    let round=dist(l[0],l[8])<0.3*(b[2]-b[0]);
    let smile=if round{0.}else{((l[4][1]-ends)/(0.35*wide*m.size)).clamp(-1.,1.)};
    m.at=if m.half{[m.at[0].max(b[2]),(b[1]+b[3])*0.5]}else{[(b[0]+b[2])*0.5,if round{(b[1]+b[3])*0.5}else{l[4][1]-0.14*wide*smile*m.size}]};
    if let Some(f)=m.forms.first_mut().filter(|_|!m.half){f.smile=smile;}
}
/// Moves one point of the mouth line. The lips stay in front of the hinge and the points between
/// them keep their order, so that the line never folds over itself.
fn steer(line:&mut [[f32;2]],k:usize,to:[f32;2]){
    let n=line.len()-1;
    let (lips,hinge)=(line[0],line[n]);
    let along=|(o,x):([f32;2],[f32;2]),p:[f32;2]|{
        let (e,q)=([x[0]-o[0],x[1]-o[1]],[p[0]-o[0],p[1]-o[1]]);
        let l=(e[0]*e[0]+e[1]*e[1]).max(1e-6);
        [(q[0]*e[0]+q[1]*e[1])/l,(q[1]*e[0]-q[0]*e[1])/l]
    };
    let back=|(o,x):([f32;2],[f32;2]),[t,u]:[f32;2]|{
        let e=[x[0]-o[0],x[1]-o[1]];
        [o[0]+e[0]*t-e[1]*u,o[1]+e[1]*t+e[0]*u]
    };
    let old=(hinge,lips);
    if k==0||k==n{
        let least=(dist(lips,hinge)*0.3).clamp(3.,20.);
        let mut new=old;
        // Nor may the mouth stand up.
        if k==0{new.1=[to[0].max(hinge[0]+least),to[1]];let r=(new.1[0]-hinge[0])*1.7;new.1[1]=new.1[1].clamp(hinge[1]-r,hinge[1]+r);}
        else{new.0=[to[0].min(lips[0]-least),to[1]];let r=(lips[0]-new.0[0])*1.7;new.0[1]=new.0[1].clamp(lips[1]-r,lips[1]+r);}
        for p in line.iter_mut(){*p=back(new,along(old,*p));}
        return
    }
    let [t,u]=along(old,to);
    let (after,before)=(along(old,line[k-1])[0]-0.08,along(old,line[k+1])[0]+0.08);
    line[k]=back(old,[if before<after{t.clamp(before,after)}else{(before+after)*0.5},u.clamp(-0.35,0.35)]);
}
fn pulled(h:&Hold,p:[f32;2],radius:f32,sound:u8)->Mouth{
    let mut m=h.start.clone();
    let d=[p[0]-h.from[0],p[1]-h.from[1]];
    let clear=|q:[f32;2]|[q[0].clamp(0.,300.),q[1].clamp(0.,320.)];
    match h.what{
        What::Move=>{m.at=clear([m.at[0]+d[0],m.at[1]+d[1]]);for q in &mut m.line{*q=[q[0]+d[0],q[1]+d[1]];}}
        What::Size=>m.size=(dist(p,m.at)/if m.half{1.4}else{1.}).clamp(2.,120.),
        What::Lean=>{
            let turn=|q:[f32;2]|(m.at[1]-q[1]).atan2(q[0]-m.at[0]);
            m.lean=wrap_angle(h.start.lean+turn(p)-turn(h.from)).clamp(-1.4,1.4);
        }
        What::Joint(k)=>{
            let n=m.line.len()-1;
            let to=clear([m.line[k][0]+d[0],m.line[k][1]+d[1]]);
            steer(&mut m.line,k,to);
            if k==n&&!m.low.is_empty(){m.low[1]=m.line[n];}
        }
        What::Low=>if !m.low.is_empty(){m.low[0]=clear([m.low[0][0]+d[0],m.low[0][1]+d[1]]);}
        What::Most=>{
            let c=m.line[m.line.len()-1];
            let turn=|q:[f32;2]|(q[1]-c[1]).atan2(q[0]-c[0]);
            let a=wrap_angle(turn(p)-turn(m.line[0]));
            m.most=if m.line[0][0]<c[0]{-a}else{a}.clamp(0.1,1.3).max(m.drawn);
        }
        What::Push=>{
            let (c,e)=(h.start.lift(h.from),h.start.lift(p));
            if let Some(f)=m.forms.get_mut(sound as usize){for q in f.lines.iter_mut().flat_map(|t|&mut t.pts){
                let w=(-2.*(dist(*q,c)/radius).powi(2)).exp();
                *q=[q[0]+(e[0]-c[0])*w,q[1]+(e[1]-c[1])*w];
            }}
        }
    }
    m
}

/// The tab of the mouth, after the views and the parts.
pub(super) fn tab(ui:&mut Ui,pad:&mut SketchPad){
    if ui.selectable_label(pad.tab==MOUTH,"👄 Bouche").on_hover_text("Bouche dessinée ou mâchoire articulée, avec une forme pour chaque son").clicked()&&pad.tab!=MOUTH{pad.show_mouth();}
}
/// Tools of the sheet of the mouth.
pub(super) fn mouth_panel(ui:&mut Ui,pad:&mut SketchPad){
    save_box(ui,pad);
    ui.separator();
    ui.strong("Type de bouche");
    let now=pad.mouth.as_ref().map(|m|m.jaw);
    let ready=!pad.views[0].is_empty();
    let why=pad.no_jaw();
    if ui.add_enabled(ready,egui::Button::selectable(now==Some(false),"Bouche dessinée"))
        .on_hover_text("Posée sur le visage, elle change de forme à chaque son").clicked()&&now!=Some(false){pad.add_mouth(false);}
    if ui.add_enabled(ready&&why.is_none(),egui::Button::selectable(now==Some(true),"Mâchoire articulée"))
        .on_hover_text("Dinosaure, crocodile, bec : le bas de la tête s’ouvre autour d’une articulation")
        .on_disabled_hover_text(why.unwrap_or("Dessinez d’abord le modèle")).clicked()&&now!=Some(true){pad.add_mouth(true);}
    if let Some(why)=why.filter(|_|ready&&now.is_none()){ui.small(format!("Mâchoire articulée : {}{}",why[..1].to_lowercase(),&why[1..]));}
    let Some(mut m)=pad.mouth.clone() else{ui.separator();history(ui,pad);return};
    let k=(pad.sound as usize).min(m.forms.len().max(1)-1);
    let own=m.jaw&&m.line.is_empty();
    // A slider keeps the state from before it moved, once.
    let mut begun=false;
    let slide=|ui:&mut Ui,v:&mut f32,to:std::ops::RangeInclusive<f32>,name:&str,begun:&mut bool|{
        let r=ui.add(egui::Slider::new(v,to).text(name).fixed_decimals(2));
        *begun|=r.drag_started()||r.changed()&&!r.dragged();
    };
    ui.separator();
    ui.strong(format!("Son : {}",SOUNDS[k].0));
    ui.small(SOUNDS[k].1);
    ui.spacing_mut().slider_width=64.;
    let mut hand=false;
    if let Some(f)=m.forms.get_mut(k){
        hand=!f.lines.is_empty();
        if m.jaw{slide(ui,&mut f.open,0.0..=1.,"Ouverture",&mut begun);}
        else if hand{ui.small("Ce son est dessiné à la main.");}
        else{
            slide(ui,&mut f.open,0.0..=1.,"Ouverture",&mut begun);
            slide(ui,&mut f.wide,0.15..=1.4,"Largeur",&mut begun);
            slide(ui,&mut f.round,0.0..=1.,"Rondeur",&mut begun);
            slide(ui,&mut f.smile,-1.0..=1.,"Sourire",&mut begun);
            slide(ui,&mut f.teeth,0.0..=1.,"Dents",&mut begun);
            slide(ui,&mut f.tongue,0.0..=1.,"Langue",&mut begun);
        }
        let first=mouth::form(k);
        if ui.add_enabled(*f!=first,egui::Button::new("Forme d’origine de ce son")).clicked(){*f=first;begun=true;}
    }
    if !m.jaw{
        ui.add_space(4.);
        ui.strong("Outils");
        let desk=&mut pad.desk;
        ui.horizontal(|ui|{
            ui.selectable_value(&mut desk.tool,PLACE,"Placer").on_hover_text("Place, taille et inclinaison, pour tous les sons");
            ui.selectable_value(&mut desk.tool,DRAW,"Dessiner").on_hover_text("Dessiner la bouche de ce son à la main");
            ui.selectable_value(&mut desk.tool,BEND,"Pousser").on_hover_text("Déformer la bouche de ce son en la tirant");
        });
        if desk.tool==DRAW{
            ui.horizontal_wrapped(|ui|for (ink,name) in [(LINE_ONLY,"Trait"),(HOLE,"Intérieur"),(TOOTH,"Dents"),(TONGUES,"Langue")]{ui.selectable_value(&mut desk.ink,ink,name);});
            if let Some(f)=m.forms.get_mut(k){
                if f.lines.is_empty(){if ui.button("Partir de la forme actuelle").clicked(){f.to_hand(m.half);begun=true;}}
                else{
                    if ui.button("Effacer le dernier trait").clicked(){f.lines.pop();begun=true;}
                }
            }
        }
        if desk.tool==BEND{ui.add(egui::Slider::new(&mut desk.radius,0.1..=1.5).text("Rayon"));}
        if hand&&ui.button("Revenir aux réglages").on_hover_text("Oublie le dessin de ce son et rend les curseurs").clicked(){m.forms[k].lines.clear();begun=true;}
    }else if own||pad.desk.tool!=TAKE{pad.desk.tool=PLACE;}
    if !own&&pad.views[0].len()>1{
        let on=pad.desk.tool==TAKE;
        if ui.selectable_label(on,"Remplacer un trait du dessin").on_hover_text("Si la bouche est déjà dessinée sur le modèle : cliquez dessus, celle-ci prend sa place").clicked(){pad.desk.tool=if on{PLACE}else{TAKE};}
    }
    ui.separator();
    ui.strong(if m.jaw{"Mâchoire"}else{"Pour tous les sons"});
    if m.jaw&&!own{
        let r=ui.add(egui::Slider::new(&mut m.most,0.1..=1.3).text("Angle max.").custom_formatter(|v,_|format!("{:.0}°",v.to_degrees())));
        begun|=r.drag_started()||r.changed()&&!r.dragged();
        let r=ui.add(egui::Slider::new(&mut m.fangs,0..=24).text("Dents"));
        begun|=r.drag_started()||r.changed()&&!r.dragged();
        if m.fangs>0{slide(ui,&mut m.bite,0.1..=1.2,"Longueur",&mut begun);}
        begun|=ui.checkbox(&mut m.tongue,"Langue").changed();
    }
    if !m.jaw&&pad.sideways(){
        let r=ui.checkbox(&mut m.half,"Bouche vue de côté").on_hover_text("De profil, on ne voit que la moitié de la bouche, du coin jusqu’aux lèvres");
        begun|=r.changed();
    }
    if !own{ui.horizontal(|ui|for (i,name) in ["Intérieur","Dents","Langue"].iter().enumerate(){
        let mut c=Color32::from_rgb(m.colors[i][0],m.colors[i][1],m.colors[i][2]);
        let r=egui::color_picker::color_edit_button_srgba(ui,&mut c,egui::color_picker::Alpha::Opaque).on_hover_text(*name);
        if r.changed(){m.colors[i]=c.to_array();begun|=!r.dragged();}
    });}
    if m.jaw&&!own{
        let mut open=!m.low.is_empty();
        if ui.checkbox(&mut open,"Gueule dessinée ouverte").on_hover_text("Cochez si votre dessin montre déjà les deux mâchoires écartées").changed(){
            if !open{m.line=resample(&pad.upper(&m),4);m.low.clear();m.drawn=0.;begun=true;}
            else if mouth::settle_open(&mut m,&pad.views[0],pad.head_spots(),true){begun=true;}
            else{pad.message="Croquade ne trouve pas de gueule ouverte dans ce dessin : le contour doit rentrer entre les deux mâchoires.".into();}
            pad.desk.lens=None;
        }
    }
    if !own&&ui.button("Placer automatiquement").on_hover_text("Cherche la bouche d’après la tête et le squelette").clicked(){
        mouth::settle(&mut m,&pad.views[0],pad.head_spots(),pad.sideways());
        pad.desk.lens=None;begun=true;
    }
    if pad.mouth.as_ref()!=Some(&m){
        if begun{pad.checkpoint();}
        pad.mouth=Some(m);
    }else if begun{pad.checkpoint();}
    ui.separator();
    ui.strong("Essayer un mot");
    let edit=ui.add(egui::TextEdit::singleline(&mut pad.desk.word).hint_text("Bonjour").char_limit(80).desired_width(180.));
    let enter=edit.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter));
    let time=ui.input(|i|i.time);
    if ui.button("▶ Faire dire").on_hover_text("La bouche prend la forme de chaque son, sans le bruit").clicked()||enter{pad.speak(time);}
    ui.separator();
    history(ui,pad);
    if ui.button("🗑 Retirer la bouche").clicked(){pad.checkpoint();pad.mouth=None;pad.sound=0;pad.desk.saying=None;}
}
