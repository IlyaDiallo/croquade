//! The mouth of a model: either drawn on its face, or a jaw that opens around a hinge. Both
//! have one shape for each sound, so that a voice can later choose them.
use crate::obj3d::*;
use crate::paint::{Dab,Fill,Paint,PaintStroke};
use crate::solid::{P2,Part,Solid,bbox,contains,dist,resample,rings};
use serde::{Deserialize,Serialize};
use crate::sketch::Lines;
use std::borrow::Cow;

/// The sounds: what they are called, and words where they are heard.
pub const SOUNDS:[(&str,&str);10]=[
    ("Repos","Bouche fermée, quand le personnage se tait"),
    ("M B P","maman, ballon, papa : les lèvres se touchent"),
    ("F V","feu, vent : les dents du haut sur la lèvre du bas"),
    ("A","chat, grand : grande ouverte"),
    ("É È","été, fête, pain"),
    ("I","lit, midi : étirée"),
    ("O","mot, eau, bonbon : ronde"),
    ("OU U","loup, lune, feu : petite et avancée"),
    ("L N T D R","la, non, toi, dent, rat : la langue se lève"),
    ("S Z CH J","son, chat, jeu, qui, gare : les dents se rapprochent"),
];
const REST:u8=0;
pub fn quiet(say:&u8)->bool{*say==REST}
fn shut_drawing(v:&f32)->bool{*v==0.}

/// Pieces of the volumes inside an open jaw, for the paint.
pub const INSIDE:u32=900_000;
pub const TEETH:u32=900_001;
pub const TONGUE:u32=900_002;

/// What a line of a hand-drawn mouth is.
pub const LINE_ONLY:u8=0;
pub const HOLE:u8=1;
pub const TOOTH:u8=2;
pub const TONGUES:u8=3;
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Trace{pub ink:u8,pub pts:Vec<P2>}

/// The mouth for one sound. Its lines are measured from the middle of the mouth, in half widths,
/// upwards.
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Form{
    pub open:f32,
    pub wide:f32,
    pub round:f32,
    pub smile:f32,
    pub teeth:f32,
    pub tongue:f32,
    /// Drawn by hand instead of made from the settings.
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub lines:Vec<Trace>,
}
pub fn form(sound:usize)->Form{
    let [open,wide,round,smile,teeth,tongue]=[
        [0.,0.8,0.5,0.25,0.,0.],[0.,0.7,0.,0.,0.,0.],[0.2,0.8,0.3,0.,1.,0.],[0.95,0.85,0.8,0.1,0.35,0.5],[0.55,1.,0.6,0.25,0.5,0.45],
        [0.3,1.15,0.4,0.5,0.9,0.],[0.72,0.5,1.,0.,0.,0.25],[0.32,0.28,1.,0.,0.,0.],[0.42,0.85,0.6,0.15,0.4,1.],[0.2,0.95,0.6,0.15,1.,0.],
    ][sound.min(SOUNDS.len()-1)];
    Form{open,wide,round,smile,teeth,tongue,lines:vec![]}
}
/// A mouth ready to be laid: flat shapes from the bottom to the top, then lines.
#[derive(Default)]
pub struct Laid{pub flats:Vec<(Vec<P2>,u8)>,pub lines:Vec<Vec<P2>>}
fn ring_like(l:&[P2])->bool{
    let b=bbox(l);
    l.len()>3&&dist(l[0],l[l.len()-1])<0.2*((b[2]-b[0])+(b[3]-b[1]))
}
impl Form{
    /// `half`: a profile only shows the mouth from its corner (behind) to the lips (in front).
    pub fn laid(&self,half:bool)->Laid{
        if !self.lines.is_empty(){return Self::by_hand(&self.lines)}
        const N:usize=28;
        // It goes a little further than the lips: what is beyond the face is not drawn.
        let from=|t:f32|if half{t*0.6-0.4}else{t};
        let bump=|t:f32|(1.-t*t).max(0.).powf(1.-0.5*self.round);
        let bend=|t:f32|self.smile*0.35*self.wide*(t*t-0.4);
        let h=self.open;
        let up=|t:f32|bend(t)+0.38*h*bump(t);
        let low=|t:f32|bend(t)-0.78*h*bump(t);
        let x=|t:f32|self.wide*t*if half{1.4}else{1.};
        let row=|a:f32,b:f32,f:&dyn Fn(f32)->f32|(0..=N).map(|k|{let t=from(a+(b-a)*k as f32/N as f32);[x(t),f(t)]}).collect::<Vec<P2>>();
        let between=|a:f32,b:f32,f:&dyn Fn(f32)->f32,g:&dyn Fn(f32)->f32|{
            let mut v=row(a,b,f);
            v.extend(row(a,b,g).into_iter().rev());
            v.push(v[0]);v
        };
        let mut out=Laid::default();
        if h<0.04{out.lines.push(row(-1.,1.,&bend));return out}
        out.flats.push((between(-1.,1.,&up,&low),HOLE));
        if self.tongue>0.03{
            // A profile shows the front half of it.
            let (a,b)=if half{(-0.35,1.)}else{(-0.72,0.72)};
            let hill=|t:f32|{let u=(if half{(from(-0.35)-t)/from(-0.35)}else{t/0.72}).clamp(-1.,1.);if half{(1.-(1.-u.max(0.)).powi(2)).max(0.).sqrt()}else{(1.-u*u).max(0.).sqrt()}};
            let top=|t:f32|low(t)+(up(t)-low(t))*(0.15+0.65*self.tongue)*hill(t);
            out.flats.push((between(a,b,&top,&low),TONGUES));
            out.lines.push(row(a,b,&top));
        }
        if self.teeth>0.03{
            let edge=|t:f32|up(t)-(up(t)-low(t))*(0.12+0.5*self.teeth);
            out.flats.push((between(-0.93,if half{1.}else{0.93},&up,&edge),TOOTH));
            out.lines.push(row(-0.93,if half{1.}else{0.93},&edge));
        }
        out.lines.push(row(-1.,1.,&up));
        out.lines.push(row(-1.,1.,&low));
        out
    }
    fn by_hand(l:&[Trace])->Laid{
        let mut out=Laid::default();
        for t in l.iter().filter(|t|t.pts.len()>1){
            let mut p=t.pts.clone();
            if t.ink!=LINE_ONLY&&ring_like(&p){p.push(p[0]);out.flats.push((p.clone(),t.ink));}
            out.lines.push(p);
        }
        // The inside of the mouth goes under the tongue and the teeth, whatever was drawn first.
        out.flats.sort_by_key(|f|[0,0,2,1][f.1.min(3) as usize]);
        out
    }
    /// Its settings turned into lines that can be redrawn.
    pub fn to_hand(&mut self,half:bool){
        if !self.lines.is_empty(){return}
        let l=self.laid(half);
        let mut lines:Vec<Trace>=l.flats.into_iter().map(|(pts,ink)|Trace{ink,pts}).collect();
        if lines.is_empty(){lines=l.lines.into_iter().map(|pts|Trace{ink:LINE_ONLY,pts}).collect();}
        self.lines=lines;
    }
}

/// Everything about the mouth of a model. Places are measured on its main drawing.
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Mouth{
    /// A jaw that opens, instead of a mouth drawn on the face.
    pub jaw:bool,
    pub at:P2,
    /// Half its width.
    pub size:f32,
    #[serde(default)]
    pub lean:f32,
    /// Seen from the side: only one half shows on each flank.
    #[serde(default)]
    pub half:bool,
    /// One for each sound, in the order of `SOUNDS`.
    pub forms:Vec<Form>,
    /// Inside, teeth, tongue.
    pub colors:[[u8;4];3],
    /// From the lips to the hinge of the jaw.
    pub line:Vec<P2>,
    /// How far the jaw opens, in radians.
    pub most:f32,
    /// When the head was drawn with its mouth open: the lower lip, then the hinge again. The
    /// mouth is then the notch of the outline, and `line` its upper lip and its hinge.
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub low:Vec<P2>,
    /// How far it was drawn open, in radians.
    #[serde(default,skip_serializing_if="shut_drawing")]
    pub drawn:f32,
    /// Teeth of each row, on each side, and their length.
    #[serde(default)]
    pub fangs:u8,
    #[serde(default)]
    pub bite:f32,
    #[serde(default)]
    pub tongue:bool,
}
impl Mouth{
    pub fn new(jaw:bool)->Self{
        Self{jaw,at:[150.,80.],size:16.,lean:0.,half:false,forms:(0..SOUNDS.len()).map(form).collect(),
            colors:[[120,34,42,255],[252,250,242,255],[226,112,118,255]],line:vec![],most:0.6,low:vec![],drawn:0.,fangs:7,bite:0.5,tongue:true}
    }
    pub fn form(&self,sound:u8)->Form{self.forms.get(sound as usize).cloned().unwrap_or_else(||form(sound as usize))}
    /// The same mouth for a drawing measured otherwise (middle and scale of its page).
    pub fn to_model(&self,[x,y,k]:[f32;3])->Self{
        let go=|p:P2|[(p[0]-x)/k,(y-p[1])/k];
        Self{at:go(self.at),size:self.size/k,line:self.line.iter().map(|p|go(*p)).collect(),low:self.low.iter().map(|p|go(*p)).collect(),..self.clone()}
    }
    pub fn to_page(&self,[x,y,k]:[f32;3])->Self{
        let go=|p:P2|[x+p[0]*k,y-p[1]*k];
        Self{at:go(self.at),size:self.size*k,line:self.line.iter().map(|p|go(*p)).collect(),low:self.low.iter().map(|p|go(*p)).collect(),..self.clone()}
    }
    /// A point of a drawn mouth on the model; `down` on a page, where heights are counted down.
    pub fn place(&self,p:P2,down:bool)->P2{
        let (s,c)=self.lean.sin_cos();
        let (u,v)=((p[0]*c-p[1]*s)*self.size,(p[0]*s+p[1]*c)*self.size);
        [self.at[0]+u,self.at[1]+if down{-v}else{v}]
    }
    /// The way back, from a page.
    pub fn lift(&self,p:P2)->P2{
        let (u,v)=((p[0]-self.at[0])/self.size,(self.at[1]-p[1])/self.size);
        let (s,c)=self.lean.sin_cos();
        [u*c+v*s,v*c-u*s]
    }
    /// The widest angle of the jaw: at least the one it was drawn with.
    pub fn widest(&self)->f32{self.most.max(self.drawn)}
    /// The opening that gives the drawing as it is.
    pub fn still(&self)->f32{if self.jaw{self.drawn/self.widest().max(0.01)}else{0.}}
    /// Measures the notch of the outline again. False when there is none under the points.
    pub fn measure(&mut self,lines:&Lines,down:bool)->bool{
        let Some(n)=Notch::find(lines,self) else{return false};
        let a=n.spread(down);
        if !(0.03..1.4).contains(&a){return false}
        self.drawn=a;true
    }
    pub fn color(&self,ink:u8)->[u8;4]{self.colors[(ink.clamp(1,3)-1) as usize]}
    pub fn digest(&self,h:&mut crate::motion::Mix){
        use std::hash::Hasher;
        h.write(&serde_json::to_vec(self).unwrap_or_default());
    }
}

// ---------------------------------------------------------------- the mouth of a model in its pose

/// The model opens its mouth by degrees: a jaw drawn in the workshop or one of the library.
pub fn articulated(o:&Object3D)->bool{
    o.mouth.as_ref().is_some_and(|m|m.jaw)||o.mouth.is_none()&&o.template().is_some_and(|t|(o.ink.is_empty()||o.link.is_some())&&t.jaw.is_some())
}
/// It has a mouth that can take the shape of a sound.
pub fn speaks(o:&Object3D)->bool{
    o.mouth.is_some()||articulated(o)||o.ink.is_empty()&&!o.blank_face&&o.template().is_some_and(|t|t.mouth.is_some())
}
/// Gives the mouth the shape of a sound.
pub fn say(o:&mut Object3D,sound:u8){
    o.say=sound;
    o.face.mouth_open=o.mouth.as_ref().map_or_else(||form(sound as usize),|m|m.form(sound)).open;
}
/// The face of a library character, for the sound it makes.
pub fn face(o:&Object3D)->Face{
    let mut f=o.face;
    if o.say!=REST&&o.ink.is_empty()&&o.mouth.is_none(){f.mouth_width*=form(o.say as usize).wide/form(0).wide;}
    f
}
/// A drawn mouth laid on the model: what goes under its lines, then with them.
pub fn render(o:&Object3D,cam:&Camera)->[Vec<crate::model::Stroke>;2]{
    let Some(m)=o.mouth.as_ref().filter(|m|!m.jaw&&!o.ink.is_empty()) else{return Default::default()};
    crate::paint::view(o,cam).map_or_else(Default::default,|v|on_view(m,o,&v))
}
pub fn on_view(m:&Mouth,o:&Object3D,v:&crate::paint::View)->[Vec<crate::model::Stroke>;2]{
    let l=m.form(o.say).laid(m.half);
    let go=|l:&[P2]|l.iter().map(|p|m.place(*p,false)).collect::<Vec<_>>();
    let flats:Vec<_>=l.flats.iter().map(|(p,ink)|(go(p),m.color(*ink))).collect();
    let lines:Vec<_>=l.lines.iter().map(|p|go(p)).collect();
    v.decal(&flats,&lines,o.color,o.width)
}
/// A closed shape cut into small cells, row by row.
pub fn cells(poly:&[P2],rows:usize)->Vec<[P2;4]>{
    let b=bbox(poly);
    let h=(b[3]-b[1])/rows as f32;
    if h<=1e-6{return vec![]}
    let cuts=|y:f32|{
        let mut v=vec![];
        for i in 0..poly.len(){
            let ([x,a],[u,c])=(poly[i],poly[(i+1)%poly.len()]);
            if (a>y)!=(c>y){v.push(x+(y-a)*(u-x)/(c-a));}
        }
        v.sort_by(f32::total_cmp);v
    };
    let mut out=vec![];
    for r in 0..rows{
        let (y0,y1)=(b[1]+h*r as f32,b[1]+h*(r+1) as f32);
        let mid=cuts((y0+y1)*0.5);
        // The sides follow the outline when both edges of the row meet it the same way.
        let (low,top)=(cuts(y0+h*0.02),cuts(y1-h*0.02));
        for (k,c) in mid.chunks_exact(2).enumerate(){
            let same=low.len()==mid.len()&&top.len()==mid.len();
            let (l,t)=if same{([low[2*k],low[2*k+1]],[top[2*k],top[2*k+1]])}else{([c[0],c[1]],[c[0],c[1]])};
            let n=(((c[1]-c[0])/(h*1.4)).ceil() as usize).clamp(1,40);
            let at=|s:[f32;2],i:usize|s[0]+(s[1]-s[0])*i as f32/n as f32;
            for i in 0..n{out.push([[at(l,i),y0],[at(l,i+1),y0],[at(t,i+1),y1],[at(t,i),y1]]);}
        }
    }
    out
}

// ---------------------------------------------------------------- the jaw

const STEPS:f32=24.;

/// The mouth of a head drawn open: the notch of its outline.
pub struct Notch{
    line:usize,
    /// The outline, from the upper lip to the hinge, the lower lip, and back around the animal.
    ring:Vec<P2>,
    hinge:usize,
    low:usize,
}
/// A closed outline, with points close enough to be chosen one by one.
fn ring(l:&[P2])->Option<Vec<P2>>{
    if l.len()<4{return None}
    let b=bbox(l);
    let size=(b[2]-b[0]).max(b[3]-b[1]);
    if size<=0.||dist(l[0],l[l.len()-1])>0.24*size{return None}
    let mut out:Vec<P2>=vec![];
    for (i,p) in l.iter().enumerate(){
        let q=l[(i+1)%l.len()];
        let n=((dist(*p,q)/(size/160.)).ceil() as usize).max(1);
        if dist(*p,q)<size*1e-5{continue}
        for k in 0..n{let f=k as f32/n as f32;out.push([p[0]+(q[0]-p[0])*f,p[1]+(q[1]-p[1])*f]);}
    }
    (out.len()>12).then_some(out)
}
fn nearest(l:&[P2],p:P2)->(usize,f32){
    l.iter().enumerate().map(|(i,q)|(i,dist(*q,p))).min_by(|a,b|a.1.total_cmp(&b.1)).unwrap_or((0,f32::MAX))
}
impl Notch{
    /// The notch whose lips and hinge are those of the mouth. The strokes are already joined.
    fn on(ink:&Lines,m:&Mouth)->Option<Self>{
        let (a,h,b)=(*m.line.first()?,*m.line.last()?,*m.low.first()?);
        let (line,mut l)=ink.iter().enumerate().filter_map(|(i,l)|Some((i,ring(l)?)))
            .min_by(|p,q|[a,h,b].map(|s|nearest(&p.1,s).1).iter().sum::<f32>().total_cmp(&[a,h,b].map(|s|nearest(&q.1,s).1).iter().sum::<f32>()))?;
        let first=nearest(&l,a).0;
        l.rotate_left(first);
        let n=l.len();
        let (mut hinge,mut low)=(nearest(&l,h).0,nearest(&l,b).0);
        if hinge>low{l[1..].reverse();hinge=n-hinge;low=n-low;}
        (hinge>2&&hinge<n&&low>hinge+2&&low+3<n).then_some(Self{line,ring:l,hinge,low})
    }
    pub fn find(lines:&Lines,m:&Mouth)->Option<Self>{
        if m.low.is_empty(){return None}
        Self::on(&crate::solid::weld(lines,|_|false).0,m)
    }
    /// From the upper lip to the hinge.
    pub fn top(&self)->&[P2]{&self.ring[..=self.hinge]}
    fn floor(&self)->Vec<P2>{self.ring[self.hinge..=self.low].iter().rev().copied().collect()}
    /// Where each edge is at some distance of the hinge.
    fn across(&self,f:f32)->[P2;2]{
        let h=self.ring[self.hinge];
        let floor=self.floor();
        let reach=dist(self.ring[0],h).min(dist(floor[0],h))*f;
        [self.top(),&floor].map(|l|*l.iter().rev().find(|p|dist(**p,h)>=reach).unwrap_or(&l[0]))
    }
    /// The angle between the jaws, that closes them on average.
    fn spread(&self,down:bool)->f32{
        let h=self.ring[self.hinge];
        let turn=|p:P2|{let y=p[1]-h[1];(if down{-y}else{y}).atan2(p[0]-h[0])};
        [0.35,0.5,0.65,0.8,1.].map(|f|{let [a,b]=self.across(f);turn(a)-turn(b)}).iter().sum::<f32>()/5.
    }
    /// The line half way between the jaws.
    fn middle(&self)->Vec<P2>{
        let mut v:Vec<P2>=(1..=10).rev().map(|k|{let [a,b]=self.across(k as f32/10.);[(a[0]+b[0])*0.5,(a[1]+b[1])*0.5]}).collect();
        v.push(self.ring[self.hinge]);v
    }
}
/// Looks for an open mouth on a profile (page coordinates, nose to the right): upper lip, hinge
/// and lower lip. `sure`: the person says that there is one.
fn notch(lines:&Lines,head:Option<[P2;2]>,sure:bool)->Option<[P2;3]>{
    let ink=crate::solid::weld(lines,|_|false).0;
    let b=crate::sketch::bounds(lines);
    let (w,h)=(b[2]-b[0],b[3]-b[1]);
    let size=w.max(h);
    let mut best:Option<(f32,[P2;3])>=None;
    for l in ink.iter().filter_map(|l|ring(l)){
        let n=l.len();
        if bbox(&l)[2]-bbox(&l)[0]<0.12*size{continue}
        let at=|i:isize|l[i.rem_euclid(n as isize) as usize];
        for i in 0..n as isize{
            let c=at(i);
            // The bottom of a hollow that opens to the front.
            if (1..=3).any(|k|at(i-k)[0]<c[0]-1e-4||at(i+k)[0]<c[0]-1e-4){continue}
            let walk=|step:isize|{
                let mut v=vec![];let mut far=c[0];
                for k in 1..n as isize*2/3{
                    let p=at(i+k*step);
                    if p[0]<far-0.02*size{break}
                    far=far.max(p[0]);v.push(p);
                }
                v
            };
            let sides=[walk(-1),walk(1)];
            if sides.iter().any(|s|s.len()<4){continue}
            let turn=|p:P2|(c[1]-p[1]).atan2(p[0]-c[0]);
            let mut tips=sides.each_ref().map(|s|s.iter().copied().max_by(|p,q|p[0].total_cmp(&q[0])).unwrap());
            // The lips are where the edges leave the hollow.
            for _ in 0..3{
                let mid=(turn(tips[0])+turn(tips[1]))*0.5;
                tips=sides.each_ref().map(|s|s.iter().copied().max_by(|p,q|{
                    let gain=|p:P2|{let (d,a)=(dist(p,c),turn(p)-mid);d*a.cos()-d*a.sin().abs()};
                    gain(*p).total_cmp(&gain(*q))
                }).unwrap());
            }
            if turn(tips[0])<turn(tips[1]){tips.swap(0,1);}
            let (up,low)=(turn(tips[0]),turn(tips[1]));
            let deep=tips.map(|p|p[0]-c[0]).iter().copied().fold(f32::MAX,f32::min);
            let mid=(up+low)*0.5;
            // All the way from the hinge to the lips, the hollow is empty.
            let full=[0.25,0.45,0.6,0.8].iter().any(|f|contains(&l,[c[0]+deep*f*mid.cos(),c[1]-deep*f*mid.sin()]));
            if deep<size*if sure{0.015}else{0.035}||!(0.06..if sure{1.4}else{1.15}).contains(&(up-low))||mid.abs()>0.95||full{continue}
            if !sure{
                // Not the hollow between the belly and a foot.
                if tips[1][1]>b[3]-0.06*h&&tips[1][1]>c[1]{continue}
                // Two jaws are about as long, and at the front of the animal.
                let long=tips.map(|p|dist(p,c));
                if long[0].min(long[1])<0.3*long[0].max(long[1])||c[0]<b[0]+w*0.25{continue}
                // A skeleton that was not adjusted may have its head out of the drawing.
                match head.map(|[n,t]|([(n[0]+t[0])*0.5,(n[1]+t[1])*0.5],dist(n,t))).filter(|h|contains(&l,h.0)){
                    Some((q,long))=>if dist(c,q)>1.4*long.max(deep){continue},
                    None=>if c[0]<b[0]+w*0.45||c[1]>b[1]+h*0.7{continue},
                }
            }
            let score=deep*(1.+1.5*(b[3]-c[1])/h.max(1.));
            if best.as_ref().is_none_or(|b|score>b.0){best=Some((score,[tips[0],c,tips[1]]));}
        }
    }
    best.map(|b|b.1)
}
/// Places the mouth in the open mouth of the drawing, if there is one.
pub fn settle_open(m:&mut Mouth,lines:&Lines,head:Option<[P2;2]>,sure:bool)->bool{
    let Some([a,h,b])=notch(lines,head,sure) else{return false};
    let old=m.clone();
    m.line=vec![a,h];m.low=vec![b,h];
    if !m.measure(lines,true){*m=old;return false}
    m.most=m.most.max(m.drawn*1.15).min(1.3);
    true
}

/// Brings the lips and the hinge back onto the outline. False when they no longer make a mouth.
pub fn stick(m:&mut Mouth,lines:&Lines)->bool{
    let Some(n)=Notch::find(lines,m) else{return false};
    let (a,h,b)=(n.ring[0],n.ring[n.hinge],n.ring[n.low]);
    m.line=vec![a,h];m.low=vec![b,h];
    a[0]>h[0]&&b[0]>h[0]&&m.measure(lines,true)
}

/// A jaw, ready to move, and the notch when the head was drawn with its mouth open.
struct Bite{jaw:Jaw,open:Option<(Notch,Jaw,f32)>}
fn bite(o:&Object3D)->Option<(&Mouth,Bite)>{
    let (m,k)=step(o)?;
    let angle=if k==STILL{m.drawn}else{m.widest()*k as f32/STEPS};
    if m.low.is_empty(){return Some((m,Bite{jaw:Jaw::new(m,angle)?,open:None}))}
    let n=Notch::on(&crate::solid::profile::ink(o),m)?;
    let h=n.ring[n.hinge];
    let top=resample(n.top(),49);
    let mut jaw=Jaw::along(top,angle)?;
    jaw.reach=jaw.reach.max(dist(n.ring[n.low],h));
    let mut apart=Jaw::along(n.middle(),0.)?;
    apart.reach=jaw.reach;
    let open=(n,apart,m.drawn);
    // A longer lower jaw: past the upper lip, all that rounds the corner between them is its own.
    let low=shut_point(&jaw,&open,open.0.ring[open.0.low]);
    let lip=jaw.path[1];
    if dist(low,h)>dist(lip,h)*1.02{
        let ring=&open.0.ring;
        let front=ring[ring.len()-(ring.len()/40).max(2)];
        let turn=|p:P2|{let d=[p[0]-lip[0],p[1]-lip[1]];(d[1]*jaw.ahead[0]-d[0]*jaw.ahead[1]).atan2(d[0]*jaw.ahead[0]+d[1]*jaw.ahead[1])};
        let (s,c)=((turn(low)+turn(front).rem_euclid(std::f32::consts::TAU))*0.5).clamp(-0.3,1.2).sin_cos();
        let (e,r)=(jaw.ahead,jaw.reach*2.);
        jaw.path[0]=[lip[0]+(e[0]*c-e[1]*s)*r,lip[1]+(e[1]*c+e[0]*s)*r];
    }
    Some((m,Bite{jaw,open:Some(open)}))
}
/// Where a point of an open drawing is once the mouth is shut.
fn shut_point(jaw:&Jaw,(_,apart,drawn):&(Notch,Jaw,f32),p:P2)->P2{
    let below=apart.below(p);
    let h=jaw.hinge;
    let d=[p[0]-h[0],p[1]-h[1]];
    let mut q=p;
    for _ in 0..6{
        let (s,c)=(drawn*jaw.share(q,below)).sin_cos();
        q=[h[0]+d[0]*c-d[1]*s,h[1]+d[0]*s+d[1]*c];
    }
    q
}
impl Bite{
    fn shut(&self,p:V3)->V3{
        let Some(open)=&self.open else{return p};
        let q=shut_point(&self.jaw,open,[p[0],p[1]]);
        [q[0],q[1],p[2]]
    }
}
/// The same model drawn with its mouth shut: its volume is made from that, then opened.
pub fn shut(o:&Object3D)->Option<Object3D>{
    if o.mouth.as_ref()?.low.is_empty(){return None}
    let (_,b)=bite(o)?;
    let (n,..)=b.open.as_ref()?;
    let mut s=o.clone();
    let close=|p:&P2|{let q=b.shut([p[0],p[1],0.]);[q[0],q[1]]};
    s.ink=crate::solid::profile::ink(o).iter().map(|l|l.iter().map(close).collect()).collect();
    let mut l=vec![n.ring[0]];
    l.extend(n.ring[n.low..].iter().map(close));
    l.push(n.ring[0]);
    s.ink[n.line]=l;
    Some(s)
}
/// The pose of the drawing: open for a head drawn that way, shut otherwise.
const STILL:u32=1000;
/// How far a jaw is open, by steps: each one is a volume of its own.
fn step(o:&Object3D)->Option<(&Mouth,u32)>{
    let m=o.mouth.as_ref().filter(|m|m.jaw&&m.line.len()>1&&o.link.is_none()&&o.sideways())?;
    let open=o.face.mouth_open.clamp(0.,1.);
    if m.drawn>0.&&(open-m.still()).abs()<0.5/STEPS{return Some((m,STILL))}
    Some((m,(open*STEPS).round() as u32))
}
/// What the volumes of a model depend on.
pub fn key(o:&Object3D,h:&mut crate::motion::Mix){
    use std::hash::Hasher;
    if let Some((m,k))=step(o){m.digest(h);h.write_u32(k);}
}
struct Jaw{
    /// From beyond the lips to the hinge.
    path:Vec<P2>,
    hinge:P2,
    /// Toward the lips.
    ahead:P2,
    reach:f32,
    angle:f32,
}
impl Jaw{
    fn new(m:&Mouth,angle:f32)->Option<Self>{Self::along(crate::solid::pieces::flow(&m.line),angle)}
    /// From the lips to the hinge.
    fn along(mut l:Vec<P2>,angle:f32)->Option<Self>{
        // Models look to the right: the hinge is behind.
        if l[0][0]<l[l.len()-1][0]{l.reverse();}
        let hinge=l[l.len()-1];
        let reach=dist(l[0],hinge);
        if reach<0.05{return None}
        let ahead=[(l[0][0]-hinge[0])/reach,(l[0][1]-hinge[1])/reach];
        let mut path=resample(&l,49);
        path.insert(0,[path[0][0]+ahead[0]*reach*2.,path[0][1]+ahead[1]*reach*2.]);
        Some(Self{path,hinge,ahead,reach,angle})
    }
    /// Distance to the line of the mouth, positive on the side of the jaw, for what is in front
    /// of the hinge.
    fn side(&self,p:P2)->Option<f32>{
        let d=[p[0]-self.hinge[0],p[1]-self.hinge[1]];
        if d[0]*self.ahead[0]+d[1]*self.ahead[1]<=0.{return None}
        let mut best=(f32::MAX,0.);
        for w in self.path.windows(2){
            let (e,q)=([w[1][0]-w[0][0],w[1][1]-w[0][1]],[p[0]-w[0][0],p[1]-w[0][1]]);
            let l=e[0]*e[0]+e[1]*e[1];
            let f=((q[0]*e[0]+q[1]*e[1])/l.max(1e-9)).clamp(0.,1.);
            let r=dist(q,[e[0]*f,e[1]*f]);
            if r<best.0{best=(r,(e[0]*q[1]-e[1]*q[0]).signum());}
        }
        Some(best.0*best.1)
    }
    /// How much a point follows the jaw: all of it below the mouth, less and less toward the neck.
    fn share(&self,p:P2,below:bool)->f32{
        let d=[p[0]-self.hinge[0],p[1]-self.hinge[1]];
        let (a,b)=(d[0]*self.ahead[0]+d[1]*self.ahead[1],d[0]*self.ahead[1]-d[1]*self.ahead[0]);
        if a>0.&&!below||a<=0.&&b<=0.{return 0.}
        let soft=|v:f32|{let v=v.clamp(0.,1.);v*v*(3.-2.*v)};
        let turn=b.atan2(a).max(0.).to_degrees();
        let near=1.-soft((a.hypot(b)/self.reach-1.25)/0.65);
        let under=soft((turn-35.)/30.);
        (1.-soft((turn-45.)/95.))*(1.-under*(1.-near))
    }
    fn turned(&self,p:V3,share:f32)->V3{
        if share<=0.{return p}
        let (s,c)=(-self.angle*share).sin_cos();
        let d=[p[0]-self.hinge[0],p[1]-self.hinge[1]];
        [self.hinge[0]+d[0]*c-d[1]*s,self.hinge[1]+d[0]*s+d[1]*c,p[2]]
    }
    fn below(&self,p:P2)->bool{self.side(p).is_none_or(|s|s>0.)}
    /// Where a point of the closed model goes.
    fn carry(&self,p:V3)->V3{let q=[p[0],p[1]];self.turned(p,self.share(q,self.below(q)))}
    /// Cuts a volume along the mouth and lowers its jaw. Gives how thick it is along the cut.
    fn split(&self,part:&mut Part)->Vec<(f32,f32)>{
        let old=part.verts.clone();
        let side:Vec<Option<f32>>=old.iter().map(|v|self.side([v[0],v[1]])).collect();
        let mut verts:Vec<V3>=old.iter().zip(&side).map(|(v,s)|self.turned(*v,self.share([v[0],v[1]],s.is_none_or(|s|s>0.)))).collect();
        let mut rim=vec![];
        let mut made:std::collections::HashMap<(u32,u32),[u32;2]>=Default::default();
        let mut tris=Vec::with_capacity(part.tris.len());
        for t in &part.tris{
            let s=t.map(|i|side[i as usize]);
            let ([Some(a),Some(b),Some(c)],true)=(s,s.iter().flatten().any(|v|*v>0.)&&s.iter().flatten().any(|v|*v<=0.)) else{tris.push(*t);continue};
            let s=[a,b,c].map(|v|v>0.);
            // The corner that is alone on its side comes first.
            let k=(0..3).find(|&k|s[k]!=s[(k+1)%3]&&s[k]!=s[(k+2)%3]).unwrap();
            let [i,j,l]=[t[k],t[(k+1)%3],t[(k+2)%3]];
            let mut cut=|i:u32,j:u32|*made.entry((i.min(j),i.max(j))).or_insert_with(||{
                let (u,v)=(side[i as usize].unwrap(),side[j as usize].unwrap());
                let f=(u/(u-v)).clamp(0.,1.);
                let p=lerp(old[i as usize],old[j as usize],f);
                rim.push((dist([p[0],p[1]],self.hinge),p[2].abs()));
                verts.push(p);
                verts.push(self.turned(p,self.share([p[0],p[1]],true)));
                [verts.len() as u32-2,verts.len() as u32-1]
            });
            let (p,q)=(cut(i,j),cut(i,l));
            let (own,far)=(s[k] as usize,1-s[k] as usize);
            tris.push([i,p[own],q[own]]);
            tris.push([p[far],j,l]);
            tris.push([p[far],l,q[far]]);
        }
        part.verts=verts;part.tris=tris;
        rim
    }
}
/// Half thickness of a cut volume at some distance of the hinge.
fn thick(rim:&[(f32,f32)],at:f32,gap:f32)->f32{
    let near=rim.iter().filter(|r|(r.0-at).abs()<gap).map(|r|r.1).fold(0.,f32::max);
    if near>0.{near}else{rim.iter().min_by(|a,b|(a.0-at).abs().total_cmp(&(b.0-at).abs())).map_or(0.,|r|r.1)}
}
/// Opens the jaw of a finished volume, or only draws the line of its closed mouth.
pub fn open(o:&Object3D,s:&mut Solid){
    let Some((m,Bite{jaw,..}))=bite(o) else{return};
    let count=s.parts.len();
    let line=&jaw.path[1..];
    // Volumes crossed by the mouth: the head, a beak drawn apart...
    let crossed:Vec<usize>=(0..count).filter(|&i|{
        let p=&s.parts[i];
        p.piece<INSIDE&&p.bone.is_none()&&p.verts.iter().any(|v|v[2]>0.01)&&p.verts.iter().any(|v|v[2]< -0.01)
            &&line.iter().step_by(4).any(|q|on(p,*q).is_some())
    }).collect();
    if crossed.is_empty(){return}
    if jaw.angle<0.005{
        for flank in [-1.,1.]{
            let mut run:Vec<(V3,Option<usize>)>=vec![];
            for q in resample(line,120){
                let at=crossed.iter().filter_map(|&i|on(&s.parts[i],q).map(|z|(z,i))).max_by(|a,b|a.0.total_cmp(&b.0));
                match at{Some((z,i))=>run.push(([q[0],q[1],z*flank],Some(i))),None=>if run.len()>1{s.details.push(std::mem::take(&mut run));}else{run.clear();}}
            }
            if run.len()>1{s.details.push(run);}
        }
        return
    }
    // The line of the mouth inside each volume, before it is cut.
    let inner:Vec<Vec<P2>>=crossed.iter().map(|&i|resample(line,73).into_iter().filter(|q|on(&s.parts[i],*q).is_some()).collect()).collect();
    let rims:Vec<Vec<(f32,f32)>>=(0..count).map(|i|jaw.split(&mut s.parts[i])).collect();
    // What is drawn on the jaw goes with it.
    for l in std::mem::take(&mut s.details){
        let mut run:Vec<(V3,Option<usize>)>=vec![];
        let mut last=None;
        for (p,k) in l{
            let side=jaw.side([p[0],p[1]]).map(|s|s>0.);
            if last.is_some_and(|l:Option<bool>|l!=side&&side.is_some()&&l.is_some()){if run.len()>1{s.details.push(std::mem::take(&mut run));}else{run.clear();}}
            run.push((jaw.carry(p),k));last=Some(side);
        }
        if run.len()>1{s.details.push(run);}
    }
    let normal=|l:&[P2],i:usize|{
        let (a,b)=(l[i.saturating_sub(1)],l[(i+1).min(l.len()-1)]);
        let d=dist(a,b).max(1e-6);
        // Toward the skull.
        [(b[1]-a[1])/d,-(b[0]-a[0])/d]
    };
    let lower=|v:&mut Vec<V3>|for q in v{*q=jaw.turned(*q,1.);};
    let put=|s:&mut Solid,piece:u32,verts:Vec<V3>,tris:Vec<[u32;3]>,mask:crate::solid::Mask|{
        let label=s.parts.len() as u16+1;
        let axis=vec![verts[verts.len()/2]];
        s.parts.push(Part{piece,verts,tris,mask,bone:None,creases:vec![],label,dark:false,axis});
    };
    let mut widest:Option<(f32,usize)>=None;
    for (n,&i) in crossed.iter().enumerate(){
        let l=&inner[n];
        if l.len()<4||rims[i].is_empty(){continue}
        let mask=s.parts[i].mask;
        let gap=jaw.reach/30.;
        const ACROSS:usize=8;
        // The palate, then the floor of the mouth.
        for floor in [false,true]{
            let (mut v,mut t)=(vec![],vec![]);
            for (k,q) in l.iter().enumerate(){
                if dist(*q,jaw.hinge)<jaw.reach*0.12{continue}
                let far=dist(*q,jaw.hinge);
                // Well inside the cheeks at the corner of the mouth.
                let h=thick(&rims[i],far,gap)*0.96*(0.6+1.6*far/jaw.reach).min(1.);
                let up=normal(l,k);
                for a in 0..=ACROSS{
                    let u=a as f32/ACROSS as f32*2.-1.;
                    let hollow=h*(0.03+0.16*(1.-u*u))*if floor{-1.}else{1.}*(dist(*q,jaw.hinge)/jaw.reach).min(1.);
                    v.push([q[0]+up[0]*hollow,q[1]+up[1]*hollow,h*u]);
                }
            }
            let w=ACROSS as u32+1;
            for r in 0..(v.len() as u32/w).saturating_sub(1){for a in 0..ACROSS as u32{
                let c=r*w+a;
                t.push([c,c+1,c+w+1]);t.push([c,c+w+1,c+w]);
            }}
            if t.is_empty(){continue}
            if floor{lower(&mut v);}
            // The back of the mouth is closed: from the side, nothing shows through its corner.
            else{
                let first=v.len() as u32;
                for q in l.iter().filter(|q|dist(**q,jaw.hinge)<jaw.reach*0.55){let p=[q[0],q[1],0.];v.push(p);v.push(jaw.turned(p,1.));}
                for r in 0..((v.len() as u32-first)/2).saturating_sub(1){let c=first+r*2;t.push([c,c+1,c+3]);t.push([c,c+3,c+2]);}
            }
            put(s,INSIDE,v,t,mask);
        }
        let long=dist(l[0],l[l.len()-1]);
        if widest.is_none_or(|w|long>w.0){widest=Some((long,n));}
    }
    let Some((long,_))=widest else{return};
    // Teeth and tongue follow the whole mouth, whatever volumes it crosses.
    let whole:Vec<P2>=resample(line,73).into_iter().filter(|q|inner.iter().flatten().any(|p|dist(*p,*q)<jaw.reach*0.02)).collect();
    if whole.len()<8{return}
    let host=|q:P2|crossed.iter().enumerate().filter(|(n,_)|inner[*n].iter().any(|p|dist(*p,q)<jaw.reach*0.03))
        .map(|(_,&i)|(thick(&rims[i],dist(q,jaw.hinge),jaw.reach/30.),i)).max_by(|a,b|a.0.total_cmp(&b.0));
    if m.fangs>0&&m.bite>0.{
        for floor in [false,true]{
            let mut group:std::collections::BTreeMap<crate::solid::Mask,(Vec<V3>,Vec<[u32;3]>)>=Default::default();
            let gap=0.72/m.fangs as f32;
            for k in 0..m.fangs{
                let at=0.06+gap*(k as f32+if floor{0.75}else{0.25});
                let i=((at*(whole.len()-1) as f32).round() as usize).min(whole.len()-1);
                let (q,up)=(whole[i],normal(&whole,i));
                let Some((h,part))=host(q) else{continue};
                let r=(gap*jaw.reach*0.44).min(h*0.5);
                let size=m.bite*jaw.reach*0.26*[1.,0.72,0.88][k as usize%3]*(1.-0.45*at);
                let sign=if floor{1.}else{-1.};
                for flank in [-1.,1.]{
                    let z=flank*(h*0.93-r*0.8).max(r*0.5);
                    let root=[q[0]-up[0]*sign*size*0.14,q[1]-up[1]*sign*size*0.14,z];
                    let tip=[q[0]+up[0]*sign*size,q[1]+up[1]*sign*size,z*0.97];
                    let rows:Vec<Vec<V3>>=[(0.,1.),(0.45,0.85),(0.8,0.42)].iter().map(|&(f,w)|{
                        let c=lerp(root,tip,f);
                        (0..10).map(|a|{let a=a as f32*std::f32::consts::TAU/10.;let (x,y)=(r*w*a.cos(),r*w*0.7*a.sin());
                            [c[0]+up[1]*x,c[1]-up[0]*x,c[2]+y]}).collect()
                    }).collect();
                    let (v,t)=rings(&rows,[root,tip]);
                    let g=group.entry(s.parts[part].mask).or_default();
                    let base=g.0.len() as u32;
                    g.0.extend(v);g.1.extend(t.into_iter().map(|t|t.map(|i|i+base)));
                }
            }
            for (mask,(mut v,t)) in group{if floor{lower(&mut v);}put(s,TEETH,v,t,mask);}
        }
    }
    // The tongue lies on the floor, once there is room for it.
    let room=jaw.angle*long*0.4;
    if m.tongue&&room>0.08*long{
        let (a,b)=(whole.len()/4,whole.len()*3/4);
        let mut rows=vec![];
        let mut middle=(whole[(a+b)/2],0usize);
        for k in 0..=14{
            let f=k as f32/14.;
            let i=a+((b-a) as f32*f).round() as usize;
            let (q,up)=(whole[i],normal(&whole,i));
            let Some((h,part))=host(q) else{continue};
            if k==7{middle=(q,part);}
            let swell=(1.-(1.-f*0.93-0.07).powi(4)).max(0.).sqrt();
            let (w,t)=(h*0.52*swell,(h*0.2).min(room*0.3)*swell);
            rows.push((0..16).map(|a|{let a=a as f32*std::f32::consts::TAU/16.;let y=t*(a.sin()+0.35);
                [q[0]+up[0]*y,q[1]+up[1]*y,w*a.cos()]}).collect::<Vec<V3>>());
        }
        if rows.len()>3{
            let mean=|r:&Vec<V3>|mul(r.iter().fold([0.;3],|a,b|add(a,*b)),1./r.len() as f32);
            let caps=[mean(&rows[0]),mean(&rows[rows.len()-1])];
            let (mut v,t)=rings(&rows,caps);
            lower(&mut v);
            let mask=s.parts[middle.1].mask;
            put(s,TONGUE,v,t,mask);
        }
    }
}
/// Half thickness of a volume at a place of the profile.
fn on(p:&Part,q:P2)->Option<f32>{
    let mut best:Option<f32>=None;
    for t in &p.tris{
        let [a,b,c]=t.map(|i|p.verts[i as usize]);
        if q[0]<a[0].min(b[0]).min(c[0])||q[0]>a[0].max(b[0]).max(c[0])||q[1]<a[1].min(b[1]).min(c[1])||q[1]>a[1].max(b[1]).max(c[1]){continue}
        let d=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]);
        if d.abs()<1e-9{continue}
        let u=((q[0]-a[0])*(c[1]-a[1])-(q[1]-a[1])*(c[0]-a[0]))/d;
        let v=((b[0]-a[0])*(q[1]-a[1])-(b[1]-a[1])*(q[0]-a[0]))/d;
        if u< -1e-4||v< -1e-4||u+v>1.0001{continue}
        let z=(a[2]+u*(b[2]-a[2])+v*(c[2]-a[2])).abs();
        if best.is_none_or(|b|z>b){best=Some(z);}
    }
    best
}
/// The paint of a model, moved with its jaw, and the colours of what is inside.
pub fn colours<'a>(o:&Object3D,paint:&'a Paint)->Cow<'a,Paint>{
    let Some((m,b))=bite(o).filter(|v|v.1.jaw.angle>=0.005||v.1.open.is_some()) else{return Cow::Borrowed(paint)};
    let jaw=&b.jaw;
    let mut p=Paint{fills:paint.fills.clone(),textures:paint.textures.clone(),strokes:vec![]};
    for (piece,color) in [INSIDE,TEETH,TONGUE].into_iter().zip(m.colors){
        if !p.fills.iter().any(|f|f.piece==piece&&f.line.is_none()){p.fills.push(Fill{color,piece,line:None,texture:None});}
    }
    for s in &paint.strokes{
        if s.pts.iter().all(|d|{let p=b.shut(d.p);p==d.p&&jaw.share([p[0],p[1]],true)==0.}){p.strokes.push(s.clone());continue}
        // A stroke that crosses the mouth is cut in two by it.
        let total=if s.total>0.{s.total}else{s.pts.windows(2).map(|w|len(sub(w[1].p,w[0].p))).sum::<f32>().max(1e-4)};
        let mut along=s.from;
        let mut run=PaintStroke{total,pts:vec![],..s.clone()};
        let mut last:Option<(V3,Option<bool>)>=None;
        for d in &s.pts{
            let shut=b.shut(d.p);
            let side=jaw.side([shut[0],shut[1]]).map(|s|s>0.);
            if let Some((q,was))=last{
                along+=len(sub(d.p,q));
                if was!=side&&was.is_some()&&side.is_some(){
                    let next=PaintStroke{from:along,total,pts:vec![],..s.clone()};
                    let done=std::mem::replace(&mut run,next);
                    if !done.pts.is_empty(){p.strokes.push(done);}
                }
            }
            run.pts.push(if d.piece<INSIDE{Dab::new(jaw.carry(shut),d.piece)}else{*d});
            last=Some((d.p,side));
        }
        if !run.pts.is_empty(){p.strokes.push(run);}
    }
    Cow::Owned(p)
}

// ---------------------------------------------------------------- where the mouth begins

/// A first place for the mouth on a drawing (page coordinates). `head`: its base and its top,
/// when they are known.
pub fn settle(m:&mut Mouth,lines:&crate::sketch::Lines,head:Option<[P2;2]>,sideways:bool){
    if lines.iter().all(|l|l.len()<2){return}
    let b=crate::sketch::bounds(lines);
    let (w,h)=(b[2]-b[0],b[3]-b[1]);
    if !sideways{
        // Under the eyes, in the middle of the head.
        let (at,size)=head.map_or(([(b[0]+b[2])*0.5,b[1]+h*0.3],h*0.06),|[n,t]|{
            let l=dist(n,t);
            ([0,1].map(|k|n[k]+(t[k]-n[k])*0.3),l*0.2)
        });
        m.at=at;m.size=size.max(3.);m.lean=0.;m.half=false;
        return
    }
    if m.jaw&&settle_open(m,lines,head,false){return}
    m.low.clear();m.drawn=0.;
    let head=head.map_or_else(||{
        // Without a skeleton, the head is what goes furthest forward in the upper half.
        let q=lines.iter().flatten().filter(|p|p[1]<b[1]+h*0.5).copied().max_by(|a,c|a[0].total_cmp(&c[0])).unwrap_or([b[2],b[1]+h*0.3]);
        [q[0]-w*0.1,q[1]]
    },|[n,t]|[(n[0]+t[0])*0.5,(n[1]+t[1])*0.5]);
    // From the middle of the head, forward to the last line that is met.
    let ray=|lean:f32|{
        let d=[lean.cos(),lean.sin()];
        lines.iter().flat_map(|l|l.windows(2)).filter_map(|s|{
            let (e,q)=([s[1][0]-s[0][0],s[1][1]-s[0][1]],[s[0][0]-head[0],s[0][1]-head[1]]);
            let den=d[0]*e[1]-d[1]*e[0];
            if den.abs()<1e-6{return None}
            let (t,u)=((q[0]*e[1]-q[1]*e[0])/den,(q[0]*d[1]-q[1]*d[0])/den);
            (t>1.&&t<w*0.5&&(0. ..=1.).contains(&u)).then_some(t)
        }).fold(0.,f32::max)
    };
    let (long,lean)=[0.12f32,0.3,0.45].into_iter().map(|a|(ray(a),a)).max_by(|a,b|a.0.total_cmp(&b.0)).filter(|v|v.0>0.).unwrap_or((w*0.08,0.2));
    let lips=[head[0]+long*lean.cos(),head[1]+long*lean.sin()];
    let hinge=[head[0]-long*0.05,head[1]+long*0.22];
    m.line=[0.,0.33,0.67,1.].map(|f|[lips[0]+(hinge[0]-lips[0])*f,lips[1]+(hinge[1]-lips[1])*f+0.03*long*(f*std::f32::consts::PI).sin()]).to_vec();
    m.at=lips;m.size=(long*0.55).max(3.);m.lean=0.;m.half=true;
}

/// A crocodile drawn with its mouth open, the lower jaw longer than the upper one.
pub fn croc()->Lines{
    use crate::solid::pieces::flow;
    let mut body=flow(&[[219.,142.],[232.,135.],[248.,126.],[256.,119.],[254.,114.],[240.,110.],[215.,107.],[199.,102.],[180.,100.],[150.,106.],[110.,112.],[70.,124.],[14.,150.]]);
    body.extend(flow(&[[14.,150.],[60.,152.],[84.,160.],[80.,190.],[96.,192.],[102.,166.],[130.,168.],[136.,166.],[134.,192.],[150.,192.],[152.,164.],[180.,158.],[230.,162.],[270.,160.],[290.,150.],[292.,140.],[283.,128.]]));
    body.extend([[283.,128.],[260.,133.],[238.,138.],[219.,142.]]);
    let eye=(0..=16).map(|k|{let a=k as f32*std::f32::consts::TAU/16.;[183.+4.*a.cos(),112.+4.*a.sin()]}).collect();
    vec![body,eye]
}

// ---------------------------------------------------------------- words

/// The sounds of a few written words, near enough to see a mouth speak.
pub fn spell(text:&str)->Vec<u8>{
    const LONG:[(&str,&[u8]);30]=[("eau",&[6]),("oin",&[7,4]),("ain",&[4]),("ein",&[4]),("ien",&[5,4]),("eux",&[7]),("eur",&[7,8]),("ez",&[4]),("er",&[4]),
        ("au",&[6]),("ou",&[7]),("oi",&[7,3]),("on",&[6]),("om",&[6]),("an",&[3]),("am",&[3]),("en",&[3]),("em",&[3]),("in",&[4]),("im",&[4]),("un",&[4]),("eu",&[7]),
        ("ai",&[4]),("ei",&[4]),("et",&[4]),("ch",&[9]),("ph",&[2]),("qu",&[9]),("gn",&[8]),("th",&[8])];
    let vowel=|c:char|"aeiouy".contains(c);
    let mut out=vec![];
    let push=|v:u8,out:&mut Vec<u8>|if out.last()!=Some(&v){out.push(v);};
    for word in text.to_lowercase().split(|c:char|!c.is_alphabetic()).filter(|w|!w.is_empty()){
        // An accent keeps its letter apart from the next one.
        let marked:Vec<(char,bool)>=word.chars().map(|c|match c{
            'à'|'â'|'ä'=>('a',true),'é'|'è'|'ê'|'ë'=>('e',true),'î'|'ï'=>('i',true),'ô'|'ö'=>('o',true),'û'|'ù'|'ü'=>('u',true),'ç'=>('s',false),c=>(c,false)
        }).collect();
        let w:Vec<char>=marked.iter().map(|c|c.0).collect();
        let mut i=0;
        while i<w.len(){
            let last=i+1==w.len();
            let group=LONG.iter().find(|(g,_)|{
                let n=g.len();
                if i+n>w.len()||!g.chars().eq(w[i..i+n].iter().copied())||marked[i..i+n].iter().any(|c|c.1){return false}
                // « on » is one sound in « bon », two in « bonne »; « er », « ez » and « et » only at the end.
                let after=w.get(i+n);
                match *g{"er"|"ez"|"et"=>after.is_none()&&i>0,_ if g.ends_with(['n','m'])=>after.is_none_or(|c|!vowel(*c)&&*c!='n'&&*c!='m'),_=>true}
            });
            if let Some((g,s))=group{for v in *s{push(*v,&mut out);}i+=g.len();continue}
            let c=w[i];
            let silent=last&&i>1&&(c=='e'&&!marked[i].1||"tsdxpz".contains(c))||c=='h';
            if !silent{
                let v=match c{'a'=>3,'e'=>4,'i'|'y'=>5,'o'=>6,'u'|'w'=>7,'m'|'b'|'p'=>1,'f'|'v'=>2,'l'|'n'|'t'|'d'|'r'=>8,_=>9};
                push(v,&mut out);
            }
            i+=1;
        }
        out.push(REST);
    }
    out
}
/// How long a sound lasts in the trial, in seconds.
pub fn lasts(sound:u8)->f64{match sound{0=>0.16,3..=7=>0.15,_=>0.09}}

/// The point is on the drawing of some closed shape (to carry the mouth with it).
pub fn inside(line:&[P2],p:P2)->bool{line.len()>3&&contains(line,p)}
