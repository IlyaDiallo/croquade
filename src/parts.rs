//! Parts drawn apart in the workshop (wings, fan tail, fins, ears...), each on its own sheet in
//! the view that suits it, and their place on the profile where they are hung.
use super::*;
use crate::solid::pieces::{self,Piece,ABOVE,FRONT,WING,TAIL,FIN,EAR,OTHER,MOST};
use crate::solid::{bbox,contains,dist};

/// Sheet of the part drawn apart.
pub(super) const APART:usize=4;
/// Sliding the parts along the body, on the profile.
pub(super) const HOOK:u8=8;
const BLUE:Color32=Color32::from_rgb(79,142,201);
const GREEN:Color32=Color32::from_rgb(46,140,90);
/// What can be added: the words of the menu, the kind of part and the view it is drawn in.
const KINDS:[(&str,u8,u8,&str);6]=[
    ("Ailes, vues de dessus",WING,ABOVE,"Oiseau, dragon, papillon : une aile ouverte, l’autre se fait par symétrie"),
    ("Queue en éventail, vue de dessus",TAIL,ABOVE,"Oiseau, sirène, baleine : une moitié, l’autre se fait par symétrie"),
    ("Nageoires, vues de dessus",FIN,ABOVE,"Poisson, dauphin, tortue : une de chaque côté"),
    ("Oreilles ou cornes, vues de face",EAR,FRONT,"Éléphant, lapin, chauve-souris : une de chaque côté"),
    ("Autre forme, vue de dessus",OTHER,ABOVE,"Tout ce qui est plat et couché : palme, flotteur, planche…"),
    ("Autre forme, vue de face",OTHER,FRONT,"Tout ce qui est plat et dressé : collerette, crête, éventail…"),
];

enum What{Shape{line:usize,handle:[i8;2],frame:[f32;4]},Push(usize),Joint(usize),Hook}
/// What a drag is changing, and the part as it was when it began.
pub(super) struct Pull{what:What,from:[f32;2],start:Piece,paint:crate::paint::Paint,seat:f32}

/// Drawings of the sample bird: profile, skeleton, open wing and fan tail.
pub(super) fn bird()->(crate::sketch::Lines,crate::anatomy::Anatomy,Vec<Piece>){
    use crate::anatomy::{tube,Anatomy};
    let oval=|x:f32,y:f32,w:f32,h:f32,lean:f32|->Vec<[f32;2]>{
        (0..=48).map(|k|{let a=k as f32*std::f32::consts::TAU/48.;let (p,q)=(w*a.cos(),h*a.sin());
            [x+p*lean.cos()-q*lean.sin(),y+p*lean.sin()+q*lean.cos()]}).collect()
    };
    let flow=crate::solid::pieces::flow;
    let lines=vec![
        oval(142.,158.,64.,29.,-0.16),
        oval(212.,124.,25.,24.,0.),
        vec![[231.,112.],[247.,117.],[264.,127.],[248.,131.],[231.,134.],[231.,112.]],
        tube(&[[138.,180.],[133.,204.],[141.,229.],[160.,232.]],4.5),
        // The wing at rest, along the flank.
        flow(&[[178.,143.],[160.,137.],[136.,140.],[110.,150.],[82.,166.],[56.,184.],[82.,185.],[110.,181.],[138.,176.],[164.,167.],[180.,154.],[178.,143.]]),
        flow(&[[164.,150.],[136.,154.],[108.,164.]]),flow(&[[158.,160.],[132.,165.],[104.,174.]]),
        oval(219.,118.,4.2,4.8,0.),
    ];
    let mut a=Anatomy::profile(3);
    a.points=vec![[108.,168.],[140.,160.],[172.,150.],[194.,138.]];
    for _ in 0..2{a.points.extend([[168.,149.],[130.,158.],[94.,170.]]);}
    for _ in 0..2{a.points.extend([[138.,182.],[133.,204.],[141.,229.]]);}
    a.points.extend([[222.,104.],[60.,183.],[60.,183.],[160.,232.],[160.,232.]]);
    let mut w=Piece::new(WING,ABOVE,[158.,144.]);
    let mut t=Piece::new(TAIL,ABOVE,[100.,172.]);
    t.id=1;t.lean=0.18;
    for p in [&mut w,&mut t]{p.lines=Piece::sample(p.kind).unwrap();}
    (lines,a,vec![w,t])
}

/// How the parts of a model are held: wings open or folded, then two sliders for each part.
pub(super) fn hold(ui:&mut Ui,o:&mut Object3D){
    if pieces::winged(o){
        let known=crate::solid::build(o).is_some_and(|s|s.fold);
        let mut folded=o.folded;
        ui.horizontal(|ui|{
            ui.strong("Ailes");
            ui.selectable_value(&mut folded,false,"Ouvertes");
            ui.add_enabled_ui(known,|ui|ui.selectable_value(&mut folded,true,"Repliées")
                .on_disabled_hover_text("Dessinez d’abord l’aile repliée sur le profil, dans l’atelier"));
        });
        pieces::fold(o,folded);
    }
    for p in pieces::list(o).to_vec(){
        if p.lines.is_empty()||p.kind==WING&&o.folded{continue}
        ui.push_id(("part",p.id),|ui|{
            ui.label(p.title());
            ui.spacing_mut().slider_width=72.;
            for c in pieces::controls(&p){
                let old=pieces::read(o,&p,c);
                let mut v=old;
                ui.add(egui::Slider::new(&mut v,-1.4..=1.4).text(c.name).custom_formatter(|v,_|format!("{:.0}°",v.to_degrees().round()+0.))).on_hover_text(c.help);
                if v!=old{pieces::write(o,&p,c,v);}
            }
        });
    }
}
/// The parts of a model placed in a case.
pub(super) fn parts_of(ui:&mut Ui,o:&mut Object3D){
    if pieces::list(o).is_empty(){return}
    ui.separator();
    ui.strong("Parties");
    hold(ui,o);
    if ui.button("Remettre les parties droites").clicked(){for p in pieces::list(o).to_vec(){pieces::rest(o,&p);}}
    ui.separator();
}
/// The same on the volume of the workshop, only to try them out.
pub(super) fn try_parts(ui:&mut Ui,pad:&mut SketchPad){
    if pad.pieces().is_empty(){return}
    pad.once();
    let Some(mut o)=pad.preview.clone() else{return};
    o.folded=pad.folded;
    o.joints=pad.trial.clone();
    hold(ui,&mut o);
    pad.folded=o.folded;pad.trial=o.joints;
    ui.small("Essai uniquement : la pose se choisit ensuite dans chaque case.");
}

impl SketchPad{
    /// The picture lying under the current sheet.
    pub(super) fn slot(&self)->usize{if self.tab==APART{2+self.piece().map_or(0,|p|p.id)}else{self.tab}}
    pub(super) fn pieces(&self)->&[Piece]{if self.link.is_some(){&[]}else{self.side.as_ref().map_or(&[],|s|&s.pieces)}}
    /// The part on its sheet, or being hung.
    pub(super) fn piece(&self)->Option<&Piece>{self.pieces().get(self.part)}
    fn piece_mut(&mut self)->Option<&mut Piece>{let k=self.part;self.side.as_mut()?.pieces.get_mut(k)}
    /// The joints of the arms are only for a wing drawn at rest on the profile.
    pub(super) fn spare_joint(&self,i:usize)->bool{
        self.pieces().iter().any(|p|p.kind==WING)&&self.anatomy.active()&&self.anatomy.kind==3&&!self.fold&&matches!(i,4..=9|17|18)
    }
    pub(super) fn add_part(&mut self,kind:u8,view:u8){
        if self.side.is_none()||self.link.is_some()||self.pieces().len()>=MOST{return}
        self.checkpoint();
        // A lone wing makes a bird; other animals keep the skeleton they have.
        if kind==WING&&self.anatomy.kind==0{self.anatomy=self.skeleton(3);}
        let points=(self.anatomy.active()&&!self.anatomy.free()).then(||self.anatomy.points.clone());
        // With bones of its own: the back, the tail end of the body, the head.
        let own=self.anatomy.free().then(||{let a=&self.anatomy;(a.ends(0),a.skull().map(|b|a.ends(b)))});
        let part=|[u,v]:[[f32;2];2],f:f32|[u[0]+(v[0]-u[0])*f,u[1]+(v[1]-u[1])*f];
        let b=if self.views[0].is_empty(){[60.,60.,240.,260.]}else{crate::sketch::bounds(&self.views[0])};
        let at=|x:f32,y:f32|[b[0]+(b[2]-b[0])*x,b[1]+(b[3]-b[1])*y];
        let hook=match (kind,&points){
            (WING,None) if own.is_some()=>part(own.unwrap().0,0.6),
            (TAIL,None) if own.is_some()=>own.unwrap().0[0],
            (EAR,None) if own.is_some_and(|o|o.1.is_some())=>part(own.unwrap().1.unwrap(),0.5),
            (WING,Some(p))=>if self.anatomy.kind==3{p[4]}else{p[2]},
            (TAIL,Some(p))=>p[0],
            // The head of a four-legged skeleton goes forward, to the nose.
            (EAR,Some(p)) if self.anatomy.kind==2=>[p[3][0]*0.7+p[16][0]*0.3,p[3][1]*0.7+p[16][1]*0.3-16.],
            (EAR,Some(p))=>[0,1].map(|k|p[3][k]*0.35+p[16][k]*0.65),
            (TAIL,None)=>at(0.12,0.5),
            (FIN,_)=>at(0.62,0.55),
            (EAR,None)=>at(0.8,0.2),
            _=>at(0.5,0.45),
        };
        let mut new=Piece::new(kind,view,hook);
        new.id=(0..MOST).find(|i|self.pieces().iter().all(|p|p.id!=*i)).unwrap();
        let (base,same)=(new.name.clone(),|n:&str,pad:&Self|pad.pieces().iter().any(|p|p.name==n));
        for k in 2..{if !same(&new.name,self){break}new.name=format!("{base} {k}");}
        self.refs[2+new.id]=None;
        if kind==WING{self.folded=false;}
        let at=self.pieces().len();
        if let Some(s)=&mut self.side{s.pieces.push(new);}
        self.trial.clear();
        self.show_part(at);
    }
    pub(super) fn show_part(&mut self,k:usize){
        if k!=self.part{self.eyes.at[eyes::PART]=Default::default();}
        self.tab=APART;self.part=k;self.preview=None;self.picked=None;self.pull=None;self.above=None;self.message.clear();
        self.tool=if self.piece().is_some_and(|w|w.lines.is_empty()){0}else{MODIFY};
    }
    fn drop_part(&mut self){
        let Some(id)=self.piece().map(|p|p.id) else{return};
        self.checkpoint();
        let k=self.part;
        if let Some(s)=&mut self.side{s.pieces.remove(k);}
        self.paint.drop_part(id,None);
        self.refs[2+id]=None;
        self.trial.clear();
        self.tab=0;self.tool=0;self.picked=None;self.part=0;
    }
    /// Starts from one of the drawings that come with the app.
    pub(super) fn start_sheet(&mut self,k:usize){
        let (name,views,kind,side)=sheets().swap_remove(k);
        self.start(views,kind,side);
        if name=="Automate"{
            self.anatomy=crate::anatomy::lantern_bones();
            // Under the visor.
            let mut m=crate::mouth::Mouth::new(false);
            m.at=[150.,63.];m.size=11.;
            self.mouth=Some(m);
        }
        if name=="Chat"{
            let (_,anatomy,mouth)=crate::anatomy::cat();
            self.anatomy=anatomy;
            self.jaw(mouth,0.6,5,0.3);
        }
        if name!="Oiseau"{return}
        let (_,anatomy,parts)=bird();
        self.anatomy=anatomy;
        if let Some(s)=&mut self.side{s.pieces=parts;s.set(4,crate::solid::profile::FOLD);}
        // The beak opens, without teeth.
        self.jaw(vec![[264.,127.],[254.,125.5],[245.,125.],[236.,125.5]],0.5,0,0.);
    }
    /// A jaw placed on a sample: its line, how far it opens, its teeth.
    fn jaw(&mut self,line:Vec<[f32;2]>,most:f32,fangs:u8,bite:f32){
        let mut m=crate::mouth::Mouth::new(true);
        crate::mouth::settle(&mut m,&self.views[0],self.head_spots(),true);
        m.at=line[0];m.line=line;m.most=most;m.fangs=fangs;m.bite=bite;m.low.clear();m.drawn=0.;
        self.mouth=Some(m);
    }
    fn seat(&mut self)->f32{
        self.object().ok().and_then(|o|crate::solid::build(&o)).and_then(|s|s.seats.get(self.part).copied()).unwrap_or(0.)
    }
    fn pull(&mut self,what:What,from:[f32;2]){
        self.checkpoint();
        let seat=if self.part_painted(){self.seat()}else{0.};
        if let Some(start)=self.piece().cloned(){self.pull=Some(Pull{what,from,start,paint:self.paint.clone(),seat});}
    }
    fn part_painted(&self)->bool{
        let id=self.piece().map(|p|p.id);
        id.is_some()&&self.paint.strokes.iter().any(|s|s.pts.iter().any(|d|pieces::owner(d.piece).map(|o|o.0)==id))
    }
    /// The part takes a new form; its brush strokes go with the lines that `moved`.
    fn reform(&mut self,new:Piece,from:&Pull,moved:&dyn Fn(usize)->bool,f:&dyn Fn([f32;2])->[f32;2]){
        if let Some(w)=self.piece_mut(){*w=new.clone();}
        self.paint=from.paint.clone();
        let Some(frame)=self.frame.filter(|_|self.part_painted()) else{return};
        let seats=[from.seat,self.seat()];
        let (old,new)=(from.start.to_model(frame),new.to_model(frame));
        self.paint.each(|d|if let Some((_,line))=pieces::owner(d.piece).filter(|o|o.0==new.id){
            d.p=new.follow(&old,seats,d.p,if moved(line){f}else{&|q|q});
        });
    }
    fn pull_to(&mut self,p:[f32;2]){
        let Some(g)=self.pull.take() else{return};
        let d=[p[0]-g.from[0],p[1]-g.from[1]];
        let mut new=g.start.clone();
        match g.what{
            What::Joint(k)=>{
                new.joints[k]=[(g.start.joints[k][0]+d[0]).clamp(0.,300.),(g.start.joints[k][1]+d[1]).clamp(0.,320.)];
                self.reform(new,&g,&|_|false,&|q|q);
            }
            What::Hook=>{
                new.hook=[g.start.hook[0]+d[0],g.start.hook[1]+d[1]];
                self.reform(new,&g,&|_|false,&|q|q);
            }
            What::Push(line)=>{
                let (c,r)=(g.from,self.push_radius);
                let f=|q:[f32;2]|{let w=(-2.*(dist(q,c)/r).powi(2)).exp();[q[0]+d[0]*w,q[1]+d[1]*w]};
                for q in &mut new.lines[line]{*q=f(*q);}
                self.reform(new,&g,&|l|l==line,&f);
            }
            What::Shape{line,handle,frame}=>{
                let (mut k,mut fixed)=([1.;2],[0.;2]);
                for a in 0..2{
                    let (lo,hi)=(frame[a],frame[a+2]);
                    fixed[a]=if handle[a]>0{lo}else{hi};
                    if handle[a]!=0&&hi-lo>0.5{k[a]=((hi-lo+d[a]*handle[a] as f32)/(hi-lo)).clamp(0.08,12.);}
                }
                let slide=handle==[0,0];
                let f=|q:[f32;2]|if slide{[q[0]+d[0],q[1]+d[1]]}else{[0,1].map(|a|fixed[a]+(q[a]-fixed[a])*k[a])};
                // Feathers drawn on the shape go with it.
                let host=&g.start.lines[line];
                let on:Vec<bool>=g.start.lines.iter().enumerate().map(|(i,l)|i==line||
                    host.len()>3&&!l.is_empty()&&l.iter().filter(|p|contains(host,**p)).count()*10>=l.len()*8).collect();
                for (l,_) in new.lines.iter_mut().zip(&on).filter(|v|*v.1){for q in l{*q=f(*q);}}
                // So do the joints of the whole wing when it is resized.
                let area=|l:&[[f32;2]]|{let b=bbox(l);(b[2]-b[0])*(b[3]-b[1])};
                if !slide&&g.start.lines.iter().all(|l|area(l)<=area(host)){for q in &mut new.joints[1..]{*q=f(*q);}}
                self.reform(new,&g,&|l|on.get(l).copied().unwrap_or(false),&f);
            }
        }
        self.pull=Some(g);
    }
    /// The places of the parts, shown on the profile.
    pub(super) fn draw_hooks(&self,painter:&Painter,pos:&dyn Fn([f32;2])->Pos2){
        for (k,p) in self.pieces().iter().enumerate(){
            let (at,strong)=(pos(p.hook),self.tool==HOOK);
            let c=if strong&&k!=self.part{GREEN.gamma_multiply(0.6)}else{GREEN};
            // The part seen edge on.
            let b=p.lines.iter().flatten().fold([f32::MAX,f32::MIN],|b,q|[b[0].min(q[1]),b[1].max(q[1])]);
            if b[0]<b[1]{
                let (sin,cos)=p.lean.sin_cos();
                let far=|y:f32|{let v=(p.joints[0][1]-y)*p.size;
                    if p.view==FRONT{[p.hook[0]-v*sin,p.hook[1]-v*cos]}else{[p.hook[0]+v*cos,p.hook[1]-v*sin]}};
                painter.line_segment([pos(far(b[0])),pos(far(b[1]))],egui::Stroke::new(if strong{4.}else{2.},c.gamma_multiply(0.6)));
            }
            let r=if strong{8.}else{5.};
            painter.circle_filled(at,r,Color32::WHITE);
            painter.circle_stroke(at,r,egui::Stroke::new(2.5,c));
            if strong{painter.text(at+Vec2::new(0.,-14.),Align2::CENTER_BOTTOM,p.title(),egui::FontId::proportional(15.),c);}
        }
    }
    /// Slides a part along the body.
    pub(super) fn hook_input(&mut self,ui:&Ui,resp:&Response,sheet:&dyn Fn(Pos2)->[f32;2],reach:f32){
        if resp.drag_started(){if let Some(p)=ui.input(|i|i.pointer.press_origin()).map(sheet){
            let near=self.pieces().iter().enumerate().map(|(k,q)|(k,dist(q.hook,p))).filter(|v|v.1<reach).min_by(|a,b|a.1.total_cmp(&b.1));
            if let Some((k,_))=near{self.part=k;}
            self.pull(What::Hook,p);
            // Pressed elsewhere, the part comes under the pointer.
            if near.is_none(){if let Some(g)=&mut self.pull{g.from=g.start.hook;}}
        }}
        if let (true,Some(p))=(resp.dragged(),resp.interact_pointer_pos().map(sheet)){self.pull_to([p[0].clamp(0.,300.),p[1].clamp(0.,320.)]);}
        if resp.drag_stopped(){self.pull=None;}
    }
    /// The sheet of a part.
    pub(super) fn draw_part(&mut self,ui:&mut Ui){
        let size=ui.available_size();
        let (r,resp)=ui.allocate_exact_size(size,if self.tool>=MODIFY{Sense::click_and_drag()}else{Sense::drag()});
        let painter=ui.painter_at(r);
        painter.rect_filled(r,0.,Color32::WHITE);
        let resp=self.look(ui,resp,r,eyes::PART,true);
        let s=(r.height()-20.)/320.;
        let (origin,s)=self.eyes.at[eyes::PART].seen(r,(r.center()-Vec2::new(150.,160.)*s,s));
        let pos=|p:[f32;2]|origin+Vec2::new(p[0],p[1])*s;
        let sheet=|p:Pos2|{let q=(r.clamp(p)-origin)/s;[q.x,q.y]};
        self.receive_image(ui.ctx());
        let (front,middle,kind)=self.piece().map_or((false,false,WING),|p|(p.view==FRONT,p.middle,p.kind));
        if let Some(i)=&self.refs[self.slot()]{i.show(&painter,&pos,i.opacity);}
        let ink=Color32::from_rgb(39,44,55);
        if self.tool==REF{
            for l in self.piece().iter().flat_map(|w|&w.lines){painter.line(l.iter().copied().map(pos).collect(),egui::Stroke::new(1.4,Color32::from_gray(90)));}
            self.image_input(ui,&resp,&painter,origin,s);
            resp.on_hover_cursor(egui::CursorIcon::Move);
            return
        }
        // Measured between two gestures only: the volume would be made again at every move.
        if self.guide&&!resp.dragged(){self.above=self.object().ok().and_then(|o|pieces::body(&o,self.part));}
        if self.guide{
            let soft=Color32::from_rgb(160,196,224);
            let axis=self.above.as_ref().map_or_else(||if middle{self.piece().map_or(150.,|p|p.joints[0][0])}else{42.},|a|a.1);
            painter.line_segment([pos([axis,10.]),pos([axis,310.])],egui::Stroke::new(1.,Color32::from_rgb(201,219,231)));
            if let Some((sides,_))=&self.above{
                let mut ring:Vec<Pos2>=sides[0].iter().copied().map(pos).collect();
                ring.extend(sides[1].iter().rev().copied().map(pos));
                ring.push(ring[0]);
                painter.line(ring,egui::Stroke::new(2.,soft));
            }
            for l in self.piece().iter().flat_map(|w|&w.lines){
                painter.line(l.iter().map(|p|pos([2.*axis-p[0],p[1]])).collect(),egui::Stroke::new(1.4,Color32::from_gray(205)));
            }
            painter.text(pos([axis,8.]),Align2::CENTER_BOTTOM,if front{"haut"}else{"côté tête"},egui::FontId::proportional(14.),TEXT_SOFT);
            painter.text(pos([axis,312.]),Align2::CENTER_TOP,if front{"bas"}else{"côté queue"},egui::FontId::proportional(14.),TEXT_SOFT);
        }
        let press=ui.input(|i|i.pointer.press_origin()).map(sheet);
        let at=resp.interact_pointer_pos().map(sheet);
        match self.tool{
            0=>{
                if let (true,Some(p))=(resp.drag_started(),press){
                    self.checkpoint();
                    if let Some(w)=self.piece_mut(){w.lines.push(vec![p]);}
                }
                if let (true,Some(p))=(resp.dragged(),at){
                    if let Some(l)=self.piece_mut().and_then(|w|w.lines.last_mut()){if l.last()!=Some(&p){l.push(p);}}
                }
            }
            2=>if let (true,Some(p))=(resp.drag_started(),press){
                if let Some(k)=self.part_joint(p,16./s){self.pull(What::Joint(k),p);}
            },
            _=>{
                let (push,reach)=(self.tool==PUSH,9./s);
                let find=|pad:&Self,p:[f32;2],reach:f32|pad.piece().and_then(|w|closest(&w.lines,&|_|false,p,reach));
                if resp.clicked(){self.picked=at.and_then(|p|find(self,p,reach));}
                if let (true,Some(p))=(resp.drag_started(),press){
                    let frame=|pad:&Self,i:usize|pad.piece().and_then(|w|w.lines.get(i)).map(|l|bbox(l));
                    let handle=self.picked.filter(|_|!push).and_then(|i|frame(self,i)).and_then(|b|frame_handles(b).into_iter().find(|h|dist(h.1,p)<11./s)).map(|h|h.0);
                    if handle.is_none(){self.picked=find(self,p,if push{self.push_radius}else{reach});}
                    if let Some((line,frame))=self.picked.and_then(|i|Some((i,frame(self,i)?))){
                        self.pull(if push{What::Push(line)}else{What::Shape{line,handle:handle.unwrap_or([0,0]),frame}},p);
                    }
                }
            }
        }
        if self.tool!=0{
            if let (true,Some(p))=(resp.dragged(),at){self.pull_to(p);}
            if resp.drag_stopped(){self.pull=None;}
        }
        let Some(w)=self.piece() else{return};
        let hover=resp.hover_pos().filter(|_|self.pull.is_none()).map(sheet);
        let near=hover.filter(|_|matches!(self.tool,MODIFY|PUSH)).and_then(|p|closest(&w.lines,&|_|false,p,9./s));
        for (i,l) in w.lines.iter().enumerate(){
            let (c,k)=if self.tool==2{(Color32::from_gray(150),1.6)}else if self.picked==Some(i)&&self.tool!=0{(ACCENT,3.2)}
                else if near==Some(i){(BLUE,3.)}else{(ink,2.2)};
            painter.line(l.iter().copied().map(pos).collect(),egui::Stroke::new(k,c));
        }
        if let (MODIFY,Some(l))=(self.tool,self.picked.and_then(|i|w.lines.get(i))){
            let b=bbox(l);
            painter.rect_stroke(Rect::from_min_max(pos([b[0],b[1]]),pos([b[2],b[3]])),0.,egui::Stroke::new(1.,ACCENT),StrokeKind::Middle);
            for (_,p) in frame_handles(b){
                painter.rect_filled(Rect::from_center_size(pos(p),Vec2::splat(9.)),2.,Color32::WHITE);
                painter.rect_stroke(Rect::from_center_size(pos(p),Vec2::splat(9.)),2.,egui::Stroke::new(1.5,ACCENT),StrokeKind::Middle);
            }
        }
        if let (PUSH,Some(p))=(self.tool,resp.hover_pos()){painter.circle_stroke(p,self.push_radius*s,egui::Stroke::new(1.,ACCENT));}
        let mut cursor=if self.tool==0{egui::CursorIcon::Crosshair}else{egui::CursorIcon::Default};
        if self.bones||self.tool==2{
            let strong=self.tool==2;
            let blue=if strong||w.lines.is_empty(){BLUE}else{Color32::from_rgb(140,182,219)};
            painter.line(w.marks().iter().map(|&k|pos(w.joints[k])).collect(),egui::Stroke::new(if strong{2.4}else{1.7},blue));
            let over=hover.filter(|_|strong).and_then(|p|self.part_joint(p,16./s));
            for (k,p) in w.marks().iter().map(|&k|(k,w.joints[k])){
                let r=if over==Some(k){8.}else if strong{6.}else{4.};
                painter.circle_filled(pos(p),r,Color32::WHITE);
                painter.circle_stroke(pos(p),r,egui::Stroke::new(2.,if k==0{GREEN}else{blue}));
                if strong{painter.text(pos(p)+Vec2::new(0.,-12.),Align2::CENTER_BOTTOM,joint_name(kind,k),egui::FontId::proportional(14.),TEXT_SOFT);}
            }
            if over.is_some(){cursor=egui::CursorIcon::Grab;}
        }
        if w.lines.is_empty()&&!resp.dragged(){
            painter.text(r.left_top()+Vec2::new(18.,14.),Align2::LEFT_TOP,
                if middle{"Dessinez la moitié droite, le long du trait bleu : partez de la ligne du milieu et revenez-y.\nAjoutez ensuite les plumes ou les plis en traits simples. L’autre moitié se fait toute seule."}
                else if front{"Dessinez celle de droite, vue de face, le long du trait bleu.\nCommencez dans le corps, faites le tour et fermez le contour. L’autre se fait toute seule."}
                else{"Dessinez celle de droite, vue de dessus et à plat, le long du trait bleu.\nCommencez dans le corps, faites le tour et fermez le contour ; ajoutez ensuite les plumes en traits simples.\nL’autre se fait toute seule."},
                egui::FontId::proportional(15.),TEXT_SOFT);
        }
        resp.on_hover_cursor(if self.pull.is_some(){egui::CursorIcon::Grabbing}else{cursor});
    }
    fn part_joint(&self,at:[f32;2],reach:f32)->Option<usize>{
        let p=self.piece()?;
        p.marks().iter().map(|&k|(k,dist(p.joints[k],at))).filter(|v|v.1<reach).min_by(|a,b|a.1.total_cmp(&b.1)).map(|v|v.0)
    }
}

fn joint_name(kind:u8,k:usize)->&'static str{
    match (kind,k){(WING,0)=>"Épaule",(WING,1)=>"Coude",(WING,2)=>"Plumes",(_,0)=>"Articulation",_=>"Bout"}
}
/// One tab for each part, after the two views.
pub(super) fn tabs(ui:&mut Ui,pad:&mut SketchPad){
    let names:Vec<String>=pad.pieces().iter().enumerate().map(|(k,p)|format!("{}   {}",3+k,p.title())).collect();
    for (k,name) in names.into_iter().enumerate(){
        if ui.selectable_label(pad.tab==APART&&pad.part==k,name).clicked(){pad.show_part(k);}
    }
}
/// Adding parts to the profile, or going to those it has.
pub(super) fn parts_box(ui:&mut Ui,pad:&mut SketchPad){
    if pad.link.is_some()||pad.tab!=0{return}
    ui.strong("Parties dessinées à part");
    if pad.side.is_none(){
        ui.add_enabled(false,egui::Button::new("✚ Ajouter une partie"))
            .on_disabled_hover_text("Choisissez d’abord « Profil » comme dessin principal : les parties s’accrochent au profil du corps");
        ui.add_space(4.);
        return
    }
    let names:Vec<String>=pad.pieces().iter().map(|p|p.title().to_owned()).collect();
    for (k,name) in names.iter().enumerate(){
        if ui.button(format!("✏ {name}")).on_hover_text("Ouvrir la feuille de cette partie").clicked(){pad.show_part(k);return}
    }
    if !names.is_empty(){
        if ui.selectable_label(pad.tool==HOOK,"Accrocher les parties").on_hover_text("Les glisser le long du corps").clicked(){
            pad.tool=if pad.tool==HOOK{0}else{HOOK};pad.picked=None;
        }
        if pad.tool==HOOK{ui.small("Glissez les ronds verts. Chaque trait vert montre une partie vue par la tranche.");}
        else if pad.pieces().iter().any(|p|p.kind==WING)&&!pad.fold{ui.small("Pour l’animal posé, dessinez aussi l’aile repliée sur le corps (facultatif).");}
    }
    if names.len()<MOST{
        ui.menu_button("✚ Ajouter une partie",|ui|for (name,kind,view,help) in KINDS{
            if ui.button(name).on_hover_text(help).clicked(){pad.add_part(kind,view);ui.close();}
        }).response.on_hover_text("Ce que le profil montre mal : ailes, queue en éventail, nageoires, oreilles…");
    }
    ui.add_space(4.);
}
/// Tools of the sheet of a part.
pub(super) fn part_panel(ui:&mut Ui,pad:&mut SketchPad){
    let Some(p)=pad.piece().cloned() else{return};
    save_box(ui,pad);
    ui.separator();
    ui.strong(if p.view==FRONT{"Partie vue de face"}else{"Partie vue de dessus"});
    let mut name=p.name.clone();
    if ui.add(egui::TextEdit::singleline(&mut name).hint_text("Nom de la partie").char_limit(20).desired_width(180.)).changed(){
        if let Some(p)=pad.piece_mut(){p.name=name;}
    }
    let mut middle=p.middle;
    if p.kind!=WING{ui.horizontal(|ui|{
        ui.selectable_value(&mut middle,false,"Des deux côtés").on_hover_text("Une fois sur chaque flanc");
        ui.selectable_value(&mut middle,true,"Au milieu").on_hover_text("Une seule fois, en travers du corps : vous en dessinez une moitié");
    });}
    let ready=Piece::sample(p.kind);
    if let Some(lines)=ready.filter(|_|p.lines.is_empty()){if ui.button("Partir d’un dessin tout fait").clicked(){
        pad.checkpoint();
        let joints=Piece::new(p.kind,p.view,p.hook).joints;
        if let Some(p)=pad.piece_mut(){p.lines=lines;p.joints=joints;}
        pad.tool=MODIFY;
    }}
    ui.add_space(4.);
    ui.strong("Outils");
    let old=pad.tool;
    ui.horizontal(|ui|{
        ui.selectable_value(&mut pad.tool,MODIFY,"Modifier").on_hover_text("Choisir un trait, le déplacer, changer sa taille");
        ui.selectable_value(&mut pad.tool,PUSH,"Pousser").on_hover_text("Déformer un contour en le tirant");
    });
    ui.selectable_value(&mut pad.tool,0,"Contour et traits").on_hover_text("Un contour fait la forme ; un trait simple, une plume ou un pli");
    ui.selectable_value(&mut pad.tool,2,"Ajuster les articulations").on_hover_text("La partie pliera à ces endroits");
    ui.checkbox(&mut pad.bones,"Voir le squelette");
    if pad.tool!=old{pad.picked=None;}
    if pad.tool==PUSH{ui.add(egui::Slider::new(&mut pad.push_radius,6.0..=80.).text("Rayon"));}
    if matches!(pad.tool,MODIFY|PUSH){
        let delete=ui.add_enabled(pad.picked.is_some(),egui::Button::new("🗑 Supprimer le trait")).clicked();
        let typing=ui.ctx().memory(|m|m.focused().is_some());
        if delete||pad.pull.is_none()&&!typing&&ui.ctx().input(|i|i.key_pressed(Key::Delete)||i.key_pressed(Key::Backspace)){
            if let Some(i)=pad.picked.take(){
                pad.checkpoint();
                if let Some(w)=pad.piece_mut().filter(|w|i<w.lines.len()){w.lines.remove(i);}
                pad.paint.drop_part(p.id,Some(i));
            }
        }
    }
    ui.separator();
    ui.scope(|ui|{
        ui.spacing_mut().slider_width=98.;
        let Some(mut w)=pad.piece().cloned() else{return};
        let start=w.clone();
        let r=ui.add(egui::Slider::new(&mut w.size,0.1..=3.).logarithmic(true).show_value(false).text("Taille"))
            |ui.add(egui::Slider::new(&mut w.lean,-1.6..=1.6).show_value(false).text("Inclinaison")).on_hover_text("Comment la partie penche, vue de profil")
            |ui.add(egui::Slider::new(&mut w.thick,0.02..=0.4).logarithmic(true).show_value(false).text("Épaisseur"));
        w.middle=middle;
        if r.drag_started()||w!=start&&pad.pull.is_none(){pad.pull(What::Hook,[0.;2]);}
        if w!=start{if let Some(g)=pad.pull.take(){pad.reform(w,&g,&|_|false,&|q|q);pad.pull=Some(g);}}
        if r.drag_stopped()||pad.pull.as_ref().is_some_and(|g|matches!(g.what,What::Hook))&&!r.dragged(){pad.pull=None;}
    });
    if ui.button("Accrocher au corps…").on_hover_text("Glisser la partie à sa place, sur le profil").clicked(){pad.tab=0;pad.tool=HOOK;pad.picked=None;return}
    ui.separator();
    refs::panel(ui,pad);
    ui.separator();
    ui.checkbox(&mut pad.guide,"Voir le corps en bleu");
    ui.small("Les couleurs de cette partie se peignent sur le volume.");
    history(ui,pad);
    if pad.tab!=APART{return}
    if ui.button("Retirer cette partie").clicked(){pad.drop_part();return}
    ui.add_space(18.);
    if ui.add_sized([184.,36.],egui::Button::new(RichText::new("Calculer la 3D").strong().color(Color32::WHITE)).fill(ACCENT)).clicked(){pad.generate();}
}
