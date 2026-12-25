// Moving the models from one image to the next: which model is which, the images
// between two poses, and changes carried over to the other images. Also keeps long
// animations light (undo history, saved file, cache keys), since every image holds its
// own copy of each model.
use crate::model::{Drawing,Frame,Panel,Project,Stroke};
use crate::obj3d::*;
use serde::{Deserialize,Serialize};
use std::hash::{Hash,Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64,Ordering};

// ---------------------------------------------------------------- identity

/// A number that follows a model from one image to the next.
pub fn new_uid()->u64{
    static NEXT:AtomicU64=AtomicU64::new(0);
    let _=NEXT.compare_exchange(0,std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_or(1,|d|d.as_micros() as u64),Ordering::Relaxed,Ordering::Relaxed);
    NEXT.fetch_add(1,Ordering::Relaxed).max(1)
}
/// Older projects: the same place in the list of a scene is the same model.
pub fn identify(p:&mut Project){
    for panel in &mut p.panels{
        let mut known:Vec<(usize,String,String,u64)>=vec![];
        for d in std::iter::once(&mut panel.sketch).chain(panel.frames.iter_mut().map(|f|&mut f.drawing)){
            for (i,o) in d.objects.iter_mut().enumerate().filter(|(_,o)|o.uid==0){
                o.uid=match known.iter().find(|k|k.0==i&&k.1==o.template&&k.2==o.model_name){
                    Some(k)=>k.3,
                    None=>{let id=new_uid();known.push((i,o.template.clone(),o.model_name.clone(),id));id}
                };
            }
        }
    }
}
/// For each model of `a`, the same one in `b`: the very same, or else one of its kind.
pub fn pair(a:&[Object3D],b:&[Object3D])->Vec<Option<usize>>{
    let mut used=vec![false;b.len()];
    let mut out:Vec<Option<usize>>=a.iter().map(|o|{
        let k=b.iter().enumerate().position(|(k,q)|!used[k]&&o.uid!=0&&q.uid==o.uid)?;
        used[k]=true;Some(k)
    }).collect();
    for (o,slot) in a.iter().zip(&mut out).filter(|(_,s)|s.is_none()){
        // Not one that has its own match elsewhere in `a`.
        *slot=b.iter().enumerate().position(|(k,q)|!used[k]&&q.template==o.template&&q.model_name==o.model_name);
        if let Some(k)=*slot{used[k]=true;}
    }
    out
}

// ---------------------------------------------------------------- in-between images

pub const RHYTHMS:[&str;4]=["Régulier","Départ et arrivée doux","Départ doux","Arrivée douce"];
fn ease(kind:usize,t:f32)->f32{
    match kind{1=>t*t*(3.-2.*t),2=>t*t,3=>1.-(1.-t)*(1.-t),_=>t}
}
fn mix(a:f32,b:f32,t:f32)->f32{a+(b-a)*t}
fn grow(a:f32,b:f32,t:f32)->f32{if a>0.&&b>0.{a*(b/a).powf(t)}else{mix(a,b,t)}}
fn turn(a:f32,b:f32,t:f32)->f32{
    let full=std::f32::consts::TAU;
    a+((b-a+full*0.5).rem_euclid(full)-full*0.5)*t
}
/// Shortest rotation from one joint position to another.
fn bend(a:V3,b:V3,t:f32)->V3{
    if a==b{return a}
    let from=euler(a);
    let r=mm(&euler(b),&transpose(&from));
    let angle=((r[0][0]+r[1][1]+r[2][2]-1.)*0.5).clamp(-1.,1.).acos();
    if angle<1e-4{return b}
    let axis=[r[2][1]-r[1][2],r[0][2]-r[2][0],r[1][0]-r[0][1]];
    // Half a turn has no single axis: each angle goes its own way.
    if len(axis)<1e-3{return [0,1,2].map(|k|turn(a[k],b[k],t))}
    let [x,y,z]=normalize(axis);
    let (s,c)=(angle*t).sin_cos();let k=1.-c;
    let step=[[c+x*x*k,x*y*k-z*s,x*z*k+y*s],[y*x*k+z*s,c+y*y*k,y*z*k-x*s],[z*x*k-y*s,z*y*k+x*s,c+z*z*k]];
    to_euler(&orthonormalize(&mm(&step,&from)))
}
/// The model between two poses; it keeps the look it had in the first one.
pub fn between(a:&Object3D,b:&Object3D,t:f32,arc:f32)->Object3D{
    let mut o=a.clone();
    o.pos=[mix(a.pos[0],b.pos[0],t),mix(a.pos[1],b.pos[1],t)-4.*t*(1.-t)*arc];
    o.depth=mix(a.depth,b.depth,t);
    o.grounded=a.grounded&&b.grounded&&arc==0.;
    o.size=grow(a.size,b.size,t);
    for k in 0..3{
        o.rot[k]=turn(a.rot[k],b.rot[k],t);
        o.stretch[k]=grow(a.stretch[k],b.stretch[k],t);
        o.depth_zones[k]=mix(a.depth_zones[k],b.depth_zones[k],t);
    }
    if a.template==b.template{
        o.joints=(0..a.joints.len().max(b.joints.len())).map(|i|bend(a.joint(i),b.joint(i),t)).collect();
    }
    let (f,g)=(a.face,b.face);
    o.face=Face{
        eye_spacing:mix(f.eye_spacing,g.eye_spacing,t),eye_height:mix(f.eye_height,g.eye_height,t),eye_size:mix(f.eye_size,g.eye_size,t),
        look:[mix(f.look[0],g.look[0],t),mix(f.look[1],g.look[1],t)],
        mouth_height:mix(f.mouth_height,g.mouth_height,t),mouth_width:mix(f.mouth_width,g.mouth_width,t),
        smile:mix(f.smile,g.smile,t),mouth_open:mix(f.mouth_open,g.mouth_open,t),
        brow_height:mix(f.brow_height,g.brow_height,t),brow_angle:mix(f.brow_angle,g.brow_angle,t),
    };
    for k in 0..4{o.color[k]=mix(a.color[k] as f32,b.color[k] as f32,t).round() as u8;}
    o.width=mix(a.width,b.width,t);
    // A sound begins half way, like the pose of a drawn mouth.
    o.say=if t<0.5{a.say}else{b.say};
    // Between two poses on the ground, bending the legs must not lift the feet.
    if a.grounded&&b.grounded{
        use crate::stage::foot;
        if let (Some(p),Some(q),Some(f))=(foot(a),foot(b),foot(&o)){o.pos[1]+=mix(p,q,t)-4.*t*(1.-t)*arc-f;}
    }
    o
}
#[derive(Clone,Copy)]
pub struct Motion{
    pub count:usize,
    pub rhythm:usize,
    /// Height of the path above a straight line, in sheet pixels.
    pub arc:f32,
    /// The pencil drawings of the first image stay (scenery).
    pub drawn:bool,
}
/// The images between two others.
pub fn tween(a:&Drawing,b:&Drawing,m:&Motion)->Vec<Frame>{
    let pairs=pair(&a.objects,&b.objects);
    // Scenery drawn the same way on both images never blinks.
    let strokes:Vec<Stroke>=a.strokes.iter().filter(|s|m.drawn||b.strokes.contains(s)).cloned().collect();
    (1..=m.count).map(|k|{
        let t=ease(m.rhythm,k as f32/(m.count+1) as f32);
        let mut f=Frame::new(blend(a,b,m,&pairs,strokes.clone(),t));
        f.auto=true;f
    }).collect()
}
fn dist2(a:[f32;2],b:[f32;2])->f32{(a[0]-b[0]).powi(2)+(a[1]-b[1]).powi(2)}
/// A drawing on its way to another one (`t` from 0 to 1), for cases played one after the other.
pub fn on_the_way(a:&Drawing,b:&Drawing,t:f32,rhythm:usize,arc:f32)->Drawing{
    let m=Motion{count:1,rhythm,arc,drawn:true};
    blend(a,b,&m,&pair(&a.objects,&b.objects),a.strokes.clone(),ease(rhythm,t))
}
fn blend(a:&Drawing,b:&Drawing,m:&Motion,pairs:&[Option<usize>],strokes:Vec<Stroke>,t:f32)->Drawing{
    let objects=a.objects.iter().zip(pairs).map(|(o,p)|match p{
        // Only what travels follows the curve.
        Some(p)=>{let q=&b.objects[*p];between(o,q,t,if (o.pos[0]-q.pos[0]).hypot(o.depth-q.depth)>1.||dist2(o.pos,q.pos)>1.{m.arc}else{0.})}
        None=>o.clone()
    }).collect();
    Drawing{strokes,objects}
}
/// The two poses around an image: the last one placed by hand before, and the next one.
pub fn segment(frames:&[Frame],at:usize)->Option<(usize,usize)>{
    let n=frames.len();
    if n<2{return None}
    let key=|i:usize|!frames[i].auto||i==0||i==n-1;
    let end=(at.clamp(1,n-1)..n).find(|&i|key(i))?;
    Some(((0..end).rev().find(|&i|key(i))?,end))
}
/// Some model is placed differently on the two drawings.
pub fn moves(a:&Drawing,b:&Drawing)->bool{
    pair(&a.objects,&b.objects).iter().zip(&a.objects).any(|(p,o)|p.is_some_and(|k|Pose::of(o)!=Pose::of(&b.objects[k])))
}

// ---------------------------------------------------------------- changes for the other images

/// How a model is placed, apart from what it looks like.
#[derive(Clone,PartialEq)]
pub struct Pose{pos:[f32;2],depth:f32,grounded:bool,size:f32,rot:V3,stretch:V3,joints:Vec<V3>,face:Face,folded:bool,say:u8}
impl Pose{
    pub fn of(o:&Object3D)->Self{
        Self{pos:o.pos,depth:o.depth,grounded:o.grounded,size:o.size,rot:o.rot,stretch:o.stretch,joints:o.joints.clone(),face:o.face,folded:o.folded,say:o.say}
    }
}
/// Gives a model the same change as the one that led from `a` to `b`.
pub fn carry(a:&Pose,b:&Pose,o:&mut Object3D){
    for k in 0..2{o.pos[k]+=b.pos[k]-a.pos[k];}
    o.depth+=b.depth-a.depth;
    if a.grounded!=b.grounded{o.grounded=b.grounded;}
    if a.folded!=b.folded{o.folded=b.folded;}
    if a.size>0.{o.size=(o.size*b.size/a.size).clamp(5.,2000.);}
    for k in 0..3{
        o.rot[k]=turn(0.,o.rot[k]+b.rot[k]-a.rot[k],1.);
        if a.stretch[k]>0.{o.stretch[k]*=b.stretch[k]/a.stretch[k];}
    }
    // The joints of parts drawn apart are only written once they have moved.
    let joint=|p:&Pose,i:usize|p.joints.get(i).copied().unwrap_or([0.;3]);
    for i in 0..a.joints.len().max(b.joints.len()){
        let (p,q)=(joint(a,i),joint(b,i));
        if p==q{continue}
        let d=mm(&euler(q),&transpose(&euler(p)));
        o.set_joint(i,to_euler(&orthonormalize(&mm(&d,&euler(o.joint(i))))));
    }
    if a.face!=b.face{o.face=b.face;}
    if a.say!=b.say{o.say=b.say;}
}
/// Same shape, colours and lines as `src`, without moving.
pub fn wear(o:&mut Object3D,src:&Object3D){
    let skeleton=o.template==src.template&&(o.anatomy.alike(&src.anatomy)||src.anatomy.extends(&o.anatomy));
    let mut n=src.clone();
    n.uid=o.uid;n.pos=o.pos;n.depth=o.depth;n.grounded=o.grounded;n.rot=o.rot;n.face=o.face;n.folded=o.folded;n.say=o.say;
    n.stretch=[o.stretch[0],o.stretch[1],src.stretch[2]];
    // A redrawn model is measured afresh: keep its size only when it is comparable.
    if skeleton{n.size=o.size;n.joints=o.joints.clone();crate::solid::pieces::tidy(&mut n.joints,src.anatomy.kind==3,o.side.as_ref(),src.side.as_ref());}else{n.joints.fill([0.;3]);}
    *o=n;
}
/// Changes the look of one model everywhere in the film; tells how many images changed.
pub fn wear_everywhere(p:&mut Project,src:&Object3D)->usize{
    let mut n=0;
    if src.uid==0{return 0}
    for d in p.panels.iter_mut().flat_map(|p|std::iter::once(&mut p.sketch).chain(p.frames.iter_mut().map(|f|&mut f.drawing))){
        for o in d.objects.iter_mut().filter(|o|o.uid==src.uid){
            let old=o.clone();
            wear(o,src);
            if *o!=old{n+=1;}
        }
    }
    n
}
/// Brings models into a drawing: those already there take the given pose.
pub fn bring(d:&mut Drawing,from:&[Object3D]){
    for (o,slot) in from.iter().zip(pair(from,&d.objects)){
        match slot{Some(k)=>d.objects[k]=o.clone(),None=>d.objects.push(o.clone())}
    }
}

// ---------------------------------------------------------------- undo history

/// A state of the project that shares its unchanged images with the one before.
pub struct Snapshot{name:String,fps:u32,flow:(bool,usize,f32),pub panels:Vec<PanelState>}
pub struct PanelState{head:Panel,sketch:Arc<Drawing>,pub frames:Vec<Arc<Frame>>}
impl Snapshot{
    pub fn take(p:&Project,last:Option<&Snapshot>)->Self{
        let panels=p.panels.iter().enumerate().map(|(i,panel)|{
            let old=last.and_then(|l|l.panels.get(i));
            let n=panel.frames.len();
            let sketch=old.map(|o|&o.sketch).filter(|s|***s==panel.sketch).cloned().unwrap_or_else(||Arc::new(panel.sketch.clone()));
            let frames=panel.frames.iter().enumerate().map(|(k,f)|{
                // Same place from the start, or from the end after an insertion.
                let same=|at:Option<usize>|{let old=&old?.frames;old.get(at?).filter(|q|***q==*f).cloned()};
                same(Some(k)).or_else(||{let m=old?.frames.len();if m==n{None}else{same((m+k).checked_sub(n))}})
                    .unwrap_or_else(||Arc::new(f.clone()))
            }).collect();
            let head=Panel{title:panel.title.clone(),action:panel.action.clone(),dialogue:panel.dialogue.clone(),shot:panel.shot,
                duration:panel.duration,sketch:Drawing::default(),frames:vec![],camera:panel.camera,decor:panel.decor.clone(),fades:panel.fades,still:panel.still.clone()};
            PanelState{head,sketch,frames}
        }).collect();
        Self{name:p.name.clone(),fps:p.fps,flow:(p.flow,p.rhythm,p.arc),panels}
    }
    pub fn open(&self)->Project{
        Project{name:self.name.clone(),fps:self.fps,looks:vec![],flow:self.flow.0,rhythm:self.flow.1,arc:self.flow.2,panels:self.panels.iter().map(|p|Panel{
            sketch:(*p.sketch).clone(),frames:p.frames.iter().map(|f|(**f).clone()).collect(),..p.head.clone()
        }).collect()}
    }
}

// ---------------------------------------------------------------- saved file

/// The heavy part of a model, written once in the file for all the images that use it.
#[derive(Clone,Serialize,Deserialize,PartialEq)]
pub struct Look{
    ink:crate::sketch::Lines,
    profile:crate::sketch::Lines,
    #[serde(default)]
    link:Option<crate::transfer::Link>,
    #[serde(default)]
    paint:crate::paint::Paint,
    #[serde(default)]
    marks:Vec<SurfaceMark>,
    #[serde(default)]
    shape:Vec<Aff>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pieces:Vec<crate::solid::pieces::Piece>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    mouth:Option<crate::mouth::Mouth>,
}
fn objects(p:&mut Project)->impl Iterator<Item=&mut Object3D>{
    p.panels.iter_mut().flat_map(|p|std::iter::once(&mut p.sketch).chain(p.frames.iter_mut().map(|f|&mut f.drawing))).flat_map(|d|&mut d.objects)
}
pub fn fold(p:&Project)->Project{
    let mut p=p.clone();
    let mut looks:Vec<(u64,Look)>=vec![];
    for o in objects(&mut p){
        if o.ink.is_empty()&&o.marks.is_empty()&&o.mouth.is_none(){continue}
        let mut h=Mix(0);
        heavy(o,&mut h);
        let key=h.finish();
        let look=Look{ink:std::mem::take(&mut o.ink),profile:std::mem::take(&mut o.profile),link:o.link.take(),paint:std::mem::take(&mut o.paint),
            marks:std::mem::take(&mut o.marks),shape:std::mem::take(&mut o.shape),
            pieces:o.side.as_mut().map(|s|std::mem::take(&mut s.pieces)).unwrap_or_default(),mouth:o.mouth.take()};
        let at=looks.iter().position(|l|l.0==key&&l.1==look).unwrap_or_else(||{looks.push((key,look));looks.len()-1});
        o.look=Some(at as u32);
    }
    p.looks=looks.into_iter().map(|l|l.1).collect();
    p
}
pub fn unfold(p:&mut Project)->Result<(),String>{
    let looks=std::mem::take(&mut p.looks);
    for o in objects(p){
        let Some(i)=o.look.take() else{continue};
        let l=looks.get(i as usize).ok_or("un modèle manque dans le fichier")?.clone();
        o.ink=l.ink;o.profile=l.profile;o.link=l.link;o.paint=l.paint;o.marks=l.marks;o.shape=l.shape;o.mouth=l.mouth;
        if !l.pieces.is_empty(){o.side.get_or_insert_default().pieces=l.pieces;}
    }
    Ok(())
}

// ---------------------------------------------------------------- cache keys

/// A quick hash: every image on screen is looked up each time the window is drawn.
pub struct Mix(pub u64);
impl Hasher for Mix{
    fn finish(&self)->u64{let h=self.0;(h^h>>29).wrapping_mul(0xBF58476D1CE4E5B9)^h>>32}
    fn write(&mut self,b:&[u8]){
        for c in b.chunks(8){let mut w=[0;8];w[..c.len()].copy_from_slice(c);self.write_u64(u64::from_le_bytes(w));}
        self.write_u64(b.len() as u64);
    }
    fn write_u64(&mut self,v:u64){self.0=(self.0.rotate_left(23)^v).wrapping_mul(0x9E3779B97F4A7C15);}
    fn write_u32(&mut self,v:u32){self.write_u64(v as u64)}
    fn write_u8(&mut self,v:u8){self.write_u64(v as u64)}
    fn write_usize(&mut self,v:usize){self.write_u64(v as u64)}
}
pub fn points(l:&[[f32;2]],h:&mut Mix){
    h.write_usize(l.len());
    for p in l{h.write_u64((p[0].to_bits() as u64)<<32|p[1].to_bits() as u64);}
}
/// Drawings and link of a model.
pub fn outline(o:&Object3D,h:&mut Mix){
    for lines in [&o.ink,&o.profile]{
        h.write_usize(lines.len());
        for l in lines{points(l,h);}
    }
    for p in o.side.iter().flat_map(|s|&s.pieces){p.digest(h);}
    let Some(l)=&o.link else{return h.write_u8(0)};
    (l.scale.to_bits(),l.centre.map(f32::to_bits),l.sideways,l.pieces.len(),l.offsets.len()).hash(h);
    for v in &l.offsets{v.map(f32::to_bits).hash(h);}
    for p in &l.pieces{
        (p.bone,&p.parts,p.lines,p.twin,p.far,p.riders).hash(h);
        for r in &p.rest{points(r,h);}
    }
}
fn heavy(o:&Object3D,h:&mut Mix){
    outline(o,h);
    h.write_usize(o.paint.fills.len());
    for f in &o.paint.fills{(f.color,f.piece,f.line,f.texture).hash(h);}
    h.write_usize(o.paint.textures.len());
    for t in &o.paint.textures{(t.w,t.h,t.at.map(f32::to_bits),t.size.to_bits(),t.scale.to_bits(),&t.colors,&t.pix).hash(h);}
    h.write_usize(o.paint.strokes.len());
    for s in &o.paint.strokes{
        (s.brush,s.color,s.size.to_bits(),s.free,s.from.to_bits(),s.total.to_bits(),s.pts.len()).hash(h);
        for d in &s.pts{(d.p.map(f32::to_bits),d.piece).hash(h);}
    }
    if let Some(m)=&o.mouth{m.digest(h);}
    if !o.marks.is_empty()||!o.shape.is_empty(){
        h.write(&serde_json::to_vec(&(&o.marks,&o.shape)).unwrap_or_default());
    }
}
/// Everything the picture of a model depends on.
pub fn digest(o:&Object3D,h:&mut Mix){
    heavy(o,h);
    // Listed one by one, so that a new property can't be forgotten here.
    let places=o.side.as_ref().map(|s|&s.places);
    let Object3D{uid:_,look:_,model_name:_,ink:_,profile:_,link:_,paint:_,marks:_,shape:_,mouth:_,sheet:_,
        side:_,folded,say,anatomy,brush,depth_zones,roundness,profile_strength,blank_face,style,template,pos,depth,grounded:_,size,rot,stretch,joints,face,color,width,added,edits}=o;
    h.write(&serde_json::to_vec(&((places,(folded,say),anatomy,brush,depth_zones,roundness,profile_strength,blank_face,style,template),
        (pos,depth,size,rot,stretch,joints,face),(color,width,added,edits))).unwrap_or_default());
}
