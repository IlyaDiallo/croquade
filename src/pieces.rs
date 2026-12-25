//! Parts drawn apart, in the view that shows them best, and hung on a model drawn from its
//! side: wings, a fan tail and fins seen from above, ears and horns seen from the front.
//! Each becomes a thin volume, once in the middle or on both flanks, with its own joint.
use super::*;
use serde::{Deserialize,Serialize};

/// Paint pieces of the parts start here; below are the lines of the main drawing.
pub const PART:u32=1_000_000;
const STEP:u32=1000;
/// Number of a line of a part, for the paint.
pub fn piece(id:usize,line:usize)->u32{PART+id as u32*STEP+line as u32}
/// Which part a paint piece belongs to, and which of its lines.
pub fn owner(piece:u32)->Option<(usize,usize)>{
    piece.checked_sub(PART).map(|p|((p/STEP) as usize,(p%STEP) as usize))
}
/// Bones of the arms: the first wings of a bird use them.
pub const WINGS:std::ops::Range<usize>=4..10;
/// Bones of the parts come after those of the skeleton: six for each part.
pub const FIRST:usize=16;
const EACH:usize=6;
/// Most parts on one model.
pub const MOST:usize=8;
pub const BONES:usize=FIRST+EACH*MOST;

pub const WING:u8=0;
pub const TAIL:u8=1;
pub const FIN:u8=2;
pub const EAR:u8=3;
pub const OTHER:u8=4;
/// Views a part is drawn in.
pub const ABOVE:u8=0;
pub const FRONT:u8=1;

/// A part on its own sheet. From above, the nose is up; from the front, the sky is. The
/// middle of the body is on the left, and what is drawn is found again on the other side.
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Piece{
    /// Never changes while the part exists: its colours and poses are known by it.
    #[serde(default)]
    pub id:usize,
    #[serde(default)]
    pub kind:u8,
    #[serde(default)]
    pub name:String,
    #[serde(default)]
    pub view:u8,
    /// Once, across the middle of the body, instead of once on each flank.
    #[serde(default)]
    pub middle:bool,
    pub lines:Lines,
    /// Where it turns, then the elbow and the feathers of a wing, and its tip, on its sheet.
    pub joints:[P2;4],
    /// Where the first joint is on the profile.
    pub hook:P2,
    /// Units of the profile in one unit of the sheet of the part.
    pub size:f32,
    /// How much it leans on the profile.
    #[serde(default)]
    pub lean:f32,
    /// Thickness, as a share of its width.
    #[serde(default="thin")]
    pub thick:f32,
}
fn thin()->f32{0.07}
impl Piece{
    pub fn new(kind:u8,view:u8,hook:P2)->Self{
        let (joints,size,middle,name)=match (kind,view){
            (WING,_)=>([[62.,130.],[140.,112.],[205.,128.],[280.,152.]],0.95,false,"Aile"),
            (TAIL,_)=>([[150.,72.],[150.,130.],[150.,185.],[150.,238.]],0.5,true,"Queue"),
            (FIN,_)=>([[62.,122.],[108.,140.],[154.,158.],[198.,184.]],0.5,false,"Nageoire"),
            (EAR,_)=>([[66.,250.],[70.,200.],[76.,150.],[90.,96.]],0.4,false,"Oreille"),
            (_,FRONT)=>([[66.,250.],[70.,200.],[76.,150.],[90.,96.]],0.5,false,"Partie"),
            _=>([[62.,122.],[108.,140.],[154.,158.],[198.,184.]],0.5,false,"Partie"),
        };
        Self{id:0,kind,name:name.into(),view,middle,lines:vec![],joints,hook,size,lean:0.,thick:if kind==EAR{0.14}else{thin()}}
    }
    pub fn title(&self)->&str{if self.name.trim().is_empty(){"Aile"}else{&self.name}}
    /// Its lines are the same, drawn ready-made on the joints of an empty sheet.
    pub fn sample(kind:u8)->Option<Lines>{
        let v:Vec<Vec<P2>>=match kind{
            WING=>vec![
            vec![[44.,118.],[66.,110.],[90.,103.],[115.,98.],[140.,96.],[165.,98.],[190.,104.],[216.,113.],[242.,125.],[268.,141.],[290.,160.],
            [276.,163.],[258.,161.],[256.,174.],[245.,180.],[229.,175.],[224.,190.],[212.,196.],[197.,189.],[190.,202.],[177.,206.],[163.,197.],
            [152.,208.],[138.,209.],[126.,199.],[112.,207.],[97.,205.],[86.,196.],[66.,198.],[44.,194.],[44.,118.]],
            vec![[258.,161.],[238.,146.],[216.,134.]],vec![[229.,175.],[212.,154.],[194.,137.]],vec![[197.,189.],[184.,164.],[170.,139.]],
            vec![[163.,197.],[154.,168.],[146.,140.]],vec![[126.,199.],[121.,170.],[118.,143.]],vec![[86.,196.],[88.,172.],[90.,148.]],
            vec![[74.,144.],[110.,136.],[146.,130.],[182.,128.],[214.,133.]],
            ],
            TAIL=>vec![
                vec![[150.,58.],[160.,66.],[168.,90.],[180.,130.],[197.,172.],[216.,208.],[212.,220.],[199.,218.],[195.,230.],[182.,230.],[176.,241.],[163.,239.],[150.,246.]],
                vec![[160.,84.],[178.,150.],[199.,218.]],vec![[155.,88.],[164.,160.],[176.,241.]]],
            FIN=>vec![
                vec![[44.,100.],[80.,98.],[120.,110.],[160.,136.],[196.,172.],[208.,194.],[190.,196.],[160.,184.],[124.,175.],[84.,168.],[44.,162.],[44.,100.]],
                vec![[84.,114.],[136.,142.],[184.,184.]],vec![[80.,132.],[120.,150.],[158.,174.]],vec![[74.,148.],[104.,158.],[128.,168.]]],
            EAR=>vec![
                vec![[46.,266.],[40.,224.],[46.,174.],[64.,124.],[90.,84.],[108.,122.],[114.,174.],[106.,226.],[88.,266.],[46.,266.]],
                vec![[62.,232.],[60.,190.],[72.,148.],[88.,118.],[98.,152.],[98.,196.],[88.,234.]]],
            _=>return None
        };
        Some(v.iter().map(|l|flow(l)).collect())
    }
    /// The same part, for a profile measured otherwise (middle and scale of its page).
    pub fn to_model(&self,[x,y,k]:[f32;3])->Self{
        Self{hook:[(self.hook[0]-x)/k,(y-self.hook[1])/k],size:self.size/k,..self.clone()}
    }
    pub fn to_page(&self,[x,y,k]:[f32;3])->Self{
        Self{hook:[x+self.hook[0]*k,y-self.hook[1]*k],size:self.size*k,..self.clone()}
    }
    /// How many bones follow one another.
    pub fn bends(&self)->usize{if self.kind==WING{3}else{1}}
    /// The joints that count, with the tip.
    pub fn marks(&self)->&'static [usize]{if self.kind==WING{&[0,1,2,3]}else{&[0,3]}}
    /// Away from the first joint, and toward the nose or the sky.
    fn local(&self,p:P2)->P2{[(p[0]-self.joints[0][0])*self.size,(self.joints[0][1]-p[1])*self.size]}
    /// A point of the sheet on a flank (0 near, 1 far), `up` above the middle of the part.
    fn place(&self,p:P2,up:f32,seat:f32,flank:usize)->V3{
        let [u,v]=self.local(p);
        self.raise([u,v,-up],seat,flank)
    }
    fn raise(&self,[u,v,w]:V3,seat:f32,flank:usize)->V3{
        let z=if self.middle{u}else{(seat+u).max(0.02)};
        let (a,b)=if self.view==FRONT{(w,v)}else{(v,-w)};
        let (s,c)=self.lean.sin_cos();
        [self.hook[0]+a*c-b*s,self.hook[1]+a*s+b*c,if flank==0{-z}else{z}]
    }
    /// The way back.
    fn lay(&self,p:V3,seat:f32)->V3{
        let (x,y)=(p[0]-self.hook[0],p[1]-self.hook[1]);
        let (s,c)=self.lean.sin_cos();
        let (a,b)=(x*c+y*s,y*c-x*s);
        let u=p[2].abs()-if self.middle{0.}else{seat};
        if self.view==FRONT{[u,b,a]}else{[u,a,-b]}
    }
    /// Moves a painted point with the part, from what it was (`old`) to what it is.
    pub fn follow(&self,old:&Piece,seats:[f32;2],p:V3,f:&dyn Fn(P2)->P2)->V3{
        let [u,v,w]=old.lay(p,seats[0]);
        let q=self.local(f([old.joints[0][0]+u/old.size,old.joints[0][1]-v/old.size]));
        self.raise([q[0],q[1],w],seats[1],(p[2]>0.) as usize)
    }
    pub fn digest(&self,h:&mut crate::motion::Mix){
        use std::hash::{Hash,Hasher};
        (self.id,self.kind,self.view,self.middle).hash(h);
        h.write_usize(self.lines.len());
        for l in &self.lines{crate::motion::points(l,h);}
        for p in self.joints.iter().chain([&self.hook,&[self.size,self.lean]]){p.map(f32::to_bits).hash(h);}
        h.write_u32(self.thick.to_bits());
    }
    /// Volumes of the part, and whether each one crosses the middle in one piece.
    fn shapes(&self)->Vec<(Shape,bool)>{
        let mut v:Vec<(Shape,bool)>=self.lines.iter().enumerate().filter_map(|(i,l)|{
            let l:Vec<P2>=l.iter().map(|p|self.local(*p)).collect();
            if let Some(s)=self.middle.then(||whole(&l)).flatten().and_then(|l|Shape::new(i,&l,0.24)){return Some((s,true))}
            Some((Shape::new(i,&l,0.24)?,false))
        }).filter(|s|s.0.area>0.04).collect();
        v.sort_by(|a,b|b.0.area.total_cmp(&a.0.area));
        // A shape drawn inside another one is a detail of it.
        let mut keep:Vec<(Shape,bool)>=vec![];
        for s in v{if !keep.iter().any(|k|s.0.within(&k.0)>=0.8){keep.push(s);}}
        keep
    }
    /// The bone of a flank, `k` joints after the first one.
    fn bone(&self,arms:bool,flank:usize,k:usize)->usize{
        if arms{WINGS.start+3*flank+k}else{FIRST+EACH*self.id+3*flank+k}
    }
    fn flanks(&self)->usize{if self.middle{1}else{2}}
}
/// A half drawn against the middle line, closed by its reflection.
fn whole(l:&[P2])->Option<Vec<P2>>{
    let b=bbox(l);
    let (wide,high)=(b[2].max(0.),b[3]-b[1]);
    if l.len()<4||wide<=0.||high<=0.{return None}
    let total=length(l);
    let ends=[l[0],l[l.len()-1]];
    let closed=dist(ends[0],ends[1])<0.24*total;
    // Drawn from the middle line and back to it, without closing.
    if !closed&&ends.iter().any(|p|p[0]>0.15*wide){return None}
    if b[0]>0.12*wide{return None}
    let mut ring:Vec<P2>=resample(l,160).into_iter().map(|p|[p[0].max(0.),p[1]]).collect();
    if closed{ring.pop();}else{ring[0][0]=0.;ring[159][0]=0.;}
    let n=ring.len();
    let near=b[0].max(0.)+0.03*wide;
    let on=|i:usize|ring[i%n][0]<=near;
    // The longest stretch lying on the middle line is where the two halves meet.
    let (mut from,mut most)=(0,0);
    for i in (0..n).filter(|&i|on(i)&&!on(i+n-1)){
        let k=(0..n).take_while(|k|on(i+k)).count();
        if k>most{most=k;from=i;}
    }
    if most==0{return None}
    // Without closing, the two ends themselves are that stretch.
    let (start,count)=if closed{(from+most-1,n-most+2)}else{(0,n)};
    let mut half:Vec<P2>=(0..count).map(|k|ring[(start+k)%n]).collect();
    let last=half.len()-1;
    half[0][0]=0.;half[last][0]=0.;
    let back:Vec<P2>=half[1..last].iter().rev().map(|p|[-p[0],p[1]]).collect();
    half.extend(back);
    half.push(half[0]);
    Some(half)
}
/// A soft line through a few points.
pub fn flow(l:&[P2])->Vec<P2>{
    let n=l.len();
    let round=n>3&&l[0]==l[n-1];
    let at=|i:isize|if round{l[i.rem_euclid(n as isize-1) as usize]}else{l[i.clamp(0,n as isize-1) as usize]};
    let mut v=vec![];
    for i in 0..n as isize-1{
        let (a,b,c,d)=(at(i-1),at(i),at(i+1),at(i+2));
        for k in 0..5{
            let t=k as f32/5.;
            v.push([0,1].map(|j|0.5*(2.*b[j]+(c[j]-a[j])*t+(2.*a[j]-5.*b[j]+4.*c[j]-d[j])*t*t+(3.*b[j]-a[j]-3.*c[j]+d[j])*t*t*t)));
        }
    }
    v.push(l[n-1]);
    v
}
/// The parts of a model.
pub fn list(o:&Object3D)->&[Piece]{
    if o.link.is_some(){return &[]}
    o.side.as_ref().map_or(&[],|s|&s.pieces)
}
/// The model has wings drawn apart.
pub fn winged(o:&Object3D)->bool{list(o).iter().any(|p|p.kind==WING)}
/// These wings move the arms of a bird.
fn arms(o:&Object3D,p:&Piece)->bool{
    o.anatomy.active()&&o.anatomy.kind==3&&p.kind==WING&&list(o).iter().find(|q|q.kind==WING).is_some_and(|q|q.id==p.id)
}

/// A way to move a part: its name, the angle of the joints it changes and its direction.
#[derive(Clone,Copy)]
pub struct Control{pub name:&'static str,pub help:&'static str,axis:usize,sign:f32}
pub fn controls(p:&Piece)->[Control;2]{
    let c=|name,help,axis,sign|Control{name,help,axis,sign};
    // What points toward the tail goes up when it turns the other way.
    let behind=if p.joints[3][1]>p.joints[0][1]{-1.}else{1.};
    match (p.kind,p.view,p.middle){
        (WING,..)=>[c("Battement","Lève ou baisse les deux ailes ensemble ; le coude et les plumes suivent",1,1.),c("Avancer","Vers la tête ou vers la queue",0,-1.)],
        (_,ABOVE,false)=>[c("Lever","Vers le haut ou vers le bas, des deux côtés",1,1.),c("Avancer","Vers la tête ou vers la queue",0,-1.)],
        (_,ABOVE,true)=>[c("Lever","Vers le haut ou vers le bas",2,behind),c("Tourner","D’un côté ou de l’autre",0,1.)],
        (_,_,false)=>[c("Écarter","Vers l’extérieur ou vers le milieu",1,-1.),c("Avancer","Vers l’avant ou vers l’arrière",2,-1.)],
        _=>[c("Avancer","Vers l’avant ou vers l’arrière",2,-1.),c("Pencher","D’un côté ou de l’autre",1,1.)],
    }
}
pub fn read(o:&Object3D,p:&Piece,c:Control)->f32{o.joint(p.bone(arms(o,p),0,0))[c.axis]*c.sign}
/// Moves a part, the same way on both sides.
pub fn write(o:&mut Object3D,p:&Piece,c:Control,v:f32){
    let arms=arms(o,p);
    for flank in 0..p.flanks(){for k in 0..p.bends(){
        let share=if k==0{1.}else if p.kind==WING&&c.axis==1{[1.,0.45,0.3][k]}else{continue};
        let b=p.bone(arms,flank,k);
        let mut j=o.joint(b);
        j[c.axis]=v*share*c.sign*if flank==1&&c.axis<2{-1.}else{1.};
        o.set_joint(b,j);
    }}
}
/// Every part back to the way it was drawn.
pub fn rest(o:&mut Object3D,p:&Piece){
    let arms=arms(o,p);
    for flank in 0..2{for k in 0..3{o.set_joint(p.bone(arms,flank,k),[0.;3]);}}
}
/// Folds or opens the wings: folded, they lie on the body as they were drawn.
pub fn fold(o:&mut Object3D,on:bool){
    if on==o.folded{return}
    o.folded=on;
    for p in list(o).to_vec().iter().filter(|p|p.kind==WING){rest(o,p);}
}
/// After a change in the workshop, a part that is not the same any more keeps no pose.
pub fn tidy(joints:&mut [V3],bird:bool,old:Option<&profile::FromSide>,new:Option<&profile::FromSide>){
    let find=|s:Option<&profile::FromSide>,id:usize|s.and_then(|s|s.pieces.iter().find(|p|p.id==id)).map(|p|(p.kind,p.view,p.middle));
    for id in 0..MOST{
        if find(old,id)!=find(new,id){for j in joints.iter_mut().skip(FIRST+EACH*id).take(EACH){*j=[0.;3];}}
    }
    // A bird without its wings gets its arms back at rest.
    let first=|s:Option<&profile::FromSide>|s.and_then(|s|s.pieces.iter().find(|p|p.kind==WING)).map(|p|p.id);
    if bird&&first(old)!=first(new){for j in joints.iter_mut().skip(WINGS.start).take(WINGS.len()){*j=[0.;3];}}
}

/// Adds the parts to the volumes of a profile. `half` tells how thick the body is at a
/// place of the profile. Gives how far from the middle each one begins.
pub(super) fn add(o:&Object3D,list:&[Piece],half:&dyn Fn(P2)->f32,s:&mut Solid){
    let Some((from,to))=bones(o) else{return};
    if list.is_empty(){return}
    let free=o.anatomy.free();
    if !free{s.base=s.pivots.len();}
    let room=s.pivots.len().max(BONES);
    s.pivots.resize(room,[0.;3]);
    let mut tips=std::mem::take(&mut s.tips);
    tips.resize(room,[0.;3]);
    for p in list{
        let shapes=p.shapes();
        let mut seat=0.;
        if !p.middle{
            // A part that begins too far out is brought against the body.
            let gap=shapes.iter().map(|s|s.0.b[0]).fold(f32::MAX,f32::min);
            seat=half(p.hook)*0.82;
            if gap<f32::MAX&&gap>0.{seat=(seat-gap).max(-gap);}
        }
        s.seats.push(seat);
        if o.folded&&p.kind==WING||p.id>=MOST{continue}
        let arms=arms(o,p);
        let host=if !o.anatomy.active(){0}else if free{
            o.anatomy.nearest(&o.anatomy.middle(),p.hook).map_or(0,|b|crate::anatomy::slot(b.0))
        }else{
            (0..4).min_by(|&i,&j|seg_dist(p.hook,from[i],to[i]).total_cmp(&seg_dist(p.hook,from[j],to[j]))).unwrap()
        };
        let marks=p.marks();
        for flank in 0..p.flanks(){for k in 0..p.bends(){
            let b=p.bone(arms,flank,k);
            s.pivots[b]=p.place(p.joints[marks[k]],0.,seat,flank);
            tips[b]=p.place(p.joints[marks[k+1]],0.,seat,flank);
            if !arms{s.extra.push((b,if k==0{host}else{b-1}));}
        }}
        s.arms|=arms;
        let mask=|flank:usize|(0..p.bends()).map(|k|(1 as Mask)<<p.bone(arms,if p.middle{0}else{flank},k)).sum::<Mask>();
        let extent=shapes.iter().flat_map(|s|s.0.b).map(f32::abs).fold(1.,f32::max)*2.1;
        let mut paper=Raster::new([-extent*0.5;2],extent,500);
        let first=s.parts.len();
        for (shape,whole) in &shapes{
            let (mut v,t)=profile::inflate(&shape.poly,o.roundness);
            let most=v.iter().map(|p|p[2].abs()).fold(1e-4,f32::max);
            let thick=(shape.thick*p.thick).max(0.05);
            for q in &mut v{q[2]*=thick/most;}
            for t in &t{paper.tri(t.map(|i|v[i as usize]),(s.parts.len()+1) as u32);}
            let c=[0.,-1.].map(|w|[shape.c[0],shape.c[1],w]);
            for flank in 0..if *whole{1}else{2}{
                let label=s.parts.len() as u16+1;
                s.parts.push(Part{piece:piece(p.id,shape.line),verts:v.iter().map(|q|p.raise(*q,seat,flank)).collect(),
                    tris:t.iter().map(|t|if flank==0{*t}else{[t[0],t[2],t[1]]}).collect(),mask:mask(flank),label,dark:false,bone:None,creases:vec![],
                    // Its middle, then which way it faces.
                    axis:c.map(|c|p.raise(c,seat,flank)).to_vec()});
            }
        }
        // Lines drawn on it (feathers, rays) show on both of its faces.
        for (i,l) in p.lines.iter().enumerate(){
            if shapes.is_empty()||l.len()<2||shapes.iter().any(|s|s.0.line==i){continue}
            let mut fine=vec![];
            let gap=0.05/p.size;
            for w in l.windows(2){
                let n=((dist(w[0],w[1])/gap).ceil() as usize).clamp(1,400);
                for j in 0..n{fine.push(mix2(w[0],w[1],j as f32/n as f32));}
            }
            fine.push(l[l.len()-1]);
            for flank in 0..2{for up in [1.,-1.]{
                s.details.push(fine.iter().map(|q|{
                    let (z,id)=paper.look(p.local(*q));
                    let (w,k)=if id>0{(z.abs(),id as usize-1)}else{(0.,first)};
                    let whole=!s.parts.get(k+1).is_some_and(|q|q.piece==s.parts[k].piece);
                    (p.place(*q,w*up,seat,flank),Some(if whole{k}else{k+flank}))
                }).collect());
            }}
        }
    }
    s.tips=tips;
}
/// The body behind the sheet of a part, seen the same way: its right side then its left one,
/// and its middle line.
pub fn body(o:&Object3D,n:usize)->Option<(Lines,f32)>{
    let s=build(o)?;
    let (p,seat)=(list(o).get(n)?,*s.seats.get(n)?);
    const ROWS:usize=70;
    let k=(p.view==FRONT) as usize;
    let trunk:Vec<&Part>=s.parts.iter().filter(|p|p.piece<PART&&p.verts.iter().any(|v|v[2]>0.02)&&p.verts.iter().any(|v|v[2]< -0.02)).collect();
    let (lo,hi)=trunk.iter().flat_map(|p|&p.verts).fold((f32::MAX,f32::MIN),|b,v|(b.0.min(v[k]),b.1.max(v[k])));
    if hi-lo<0.1{return None}
    let mut wide=[0f32;ROWS];
    for v in trunk.iter().flat_map(|p|&p.verts){
        let r=(((v[k]-lo)/(hi-lo)*ROWS as f32) as usize).min(ROWS-1);
        wide[r]=wide[r].max(v[2].abs());
    }
    let old=wide;
    for r in 1..ROWS-1{wide[r]=(old[r-1]+old[r]*2.+old[r+1])*0.25;}
    let [x,y]=p.joints[0];
    let side=|sign:f32|(0..ROWS).rev().map(|r|{
        let at=lo+(hi-lo)*(r as f32+0.5)/ROWS as f32;
        [x+(sign*wide[r]-seat)/p.size,y-(at-p.hook[k])/p.size]
    }).collect::<Vec<P2>>();
    Some((vec![side(1.),side(-1.)],x-seat/p.size))
}
