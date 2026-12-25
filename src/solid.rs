// Figures drawn as separate shapes (head, ears, body, tubes for limbs...).
// Every closed outline becomes its own rounded volume: blobs are lofted between
// the front and side outlines, limbs are swept along a 3D centreline. Lines are
// then traced from the visible volumes, so limbs never melt into the body.
use crate::ink::Rig;
use crate::model::Stroke;
use crate::obj3d::*;
use crate::sketch::Lines;
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI,TAU};
use std::rc::Rc;

#[path="profile.rs"]
pub mod profile;
#[path="pieces.rs"]
pub mod pieces;
pub(crate) type P2=[f32;2];
/// Bones that carry a volume, one bit for each joint.
/// Which joints carry a volume.
#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord,Default,Debug)]
pub struct Mask([u128;3]);
impl Mask{
    /// From the first joints, as bits.
    pub const fn low(v:u128)->Self{Self([v,0,0])}
    pub fn bit(j:usize)->Self{let mut m=Self::default();m.0[j/128]=1<<(j%128);m}
    pub fn has(&self,j:usize)->bool{self.0[j/128]>>(j%128)&1==1}
    pub fn is_empty(&self)->bool{*self==Self::default()}
    pub fn meets(&self,o:Self)->bool{!(*self&o).is_empty()}
    pub fn joints(self)->impl Iterator<Item=usize>{
        self.0.into_iter().enumerate().flat_map(|(k,v)|{let mut v=v;std::iter::from_fn(move||{
            if v==0{return None}
            let j=v.trailing_zeros() as usize;v&=v-1;Some(k*128+j)
        })})
    }
    /// The joint, when there is only one.
    fn only(self)->Option<usize>{let mut v=self.joints();let j=v.next()?;v.next().is_none().then_some(j)}
    /// The main joint when nothing else was found.
    fn or_main(self)->Self{if self.is_empty(){Self::low(1)}else{self}}
}
impl std::ops::BitOr for Mask{type Output=Self;fn bitor(self,o:Self)->Self{Self([0,1,2].map(|k|self.0[k]|o.0[k]))}}
impl std::ops::BitOrAssign for Mask{fn bitor_assign(&mut self,o:Self){*self=*self|o;}}
impl std::ops::BitAnd for Mask{type Output=Self;fn bitand(self,o:Self)->Self{Self([0,1,2].map(|k|self.0[k]&o.0[k]))}}
impl std::ops::Not for Mask{type Output=Self;fn not(self)->Self{Self(self.0.map(|v|!v))}}
impl FromIterator<usize> for Mask{fn from_iter<I:IntoIterator<Item=usize>>(i:I)->Self{i.into_iter().fold(Self::default(),|m,j|m|Self::bit(j))}}
const ALL:Mask=Mask::low(0xffff);
const TORSO:usize=0;
const HEAD:usize=1;
// Bones of each group: body, head, two arms, two legs.
const GROUPS:[&[usize];6]=[&[0,1,2],&[3],&[4,5,6],&[7,8,9],&[10,11,12],&[13,14,15]];

pub(crate) fn dist(a:P2,b:P2)->f32{(a[0]-b[0]).hypot(a[1]-b[1])}
fn mix2(a:P2,b:P2,f:f32)->P2{[a[0]+(b[0]-a[0])*f,a[1]+(b[1]-a[1])*f]}
fn length(l:&[P2])->f32{l.windows(2).map(|w|dist(w[0],w[1])).sum()}
pub(crate) fn bbox(l:&[P2])->[f32;4]{
    l.iter().fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],|b,p|[b[0].min(p[0]),b[1].min(p[1]),b[2].max(p[0]),b[3].max(p[1])])
}
pub(crate) fn contains(poly:&[P2],p:P2)->bool{
    let mut odd=false;
    for i in 0..poly.len(){
        let [x,y]=poly[i];let [u,v]=poly[(i+1)%poly.len()];
        if (y>p[1])!=(v>p[1]) && p[0]<x+(p[1]-y)*(u-x)/(v-y){odd=!odd;}
    }
    odd
}
/// Points at equal distances along an open line.
pub(crate) fn resample(l:&[P2],n:usize)->Vec<P2>{
    let total=length(l);
    let mut out=Vec::with_capacity(n);
    let (mut i,mut done)=(0,0.);
    for k in 0..n{
        let at=total*k as f32/(n-1) as f32;
        while i+2<l.len() && done+dist(l[i],l[i+1])<at{done+=dist(l[i],l[i+1]);i+=1;}
        out.push(mix2(l[i],l[i+1],((at-done)/dist(l[i],l[i+1]).max(1e-6)).clamp(0.,1.)));
    }
    out
}
fn at(l:&[P2],f:f32)->P2{
    let v=f.clamp(0.,1.)*(l.len()-1) as f32;
    let i=(v as usize).min(l.len()-2);
    mix2(l[i],l[i+1],v-i as f32)
}
/// Left and right limits of an outline at height `y`, and how much of that is filled.
fn span(poly:&[P2],y:f32)->Option<(f32,f32,f32)>{
    let mut cuts=vec![];
    for i in 0..poly.len(){
        let [x,a]=poly[i];let [u,b]=poly[(i+1)%poly.len()];
        if (a>y)!=(b>y){cuts.push(x+(y-a)*(u-x)/(b-a));}
    }
    if cuts.len()<2{return None}
    cuts.sort_by(f32::total_cmp);
    let filled=cuts.chunks_exact(2).map(|c|c[1]-c[0]).sum();
    Some((cuts[0],cuts[cuts.len()-1],filled))
}

/// A closed shape recovered from a freehand line.
#[derive(Clone)]
struct Shape{
    line:usize,
    /// A leg cut out of an animal drawn in one line.
    cut:bool,
    poly:Vec<P2>,
    b:[f32;4],
    area:f32,
    c:P2,
    thick:f32,
    /// Centreline and radii when the shape is a long limb.
    axis:Option<(Vec<P2>,Vec<f32>)>,
}
impl Shape{
    /// `gap`: largest opening accepted, as a share of the line's length. Hand-drawn
    /// loops rarely meet exactly: ends that cross are trimmed, ends that miss are joined.
    fn new(line:usize,l:&[P2],gap:f32)->Option<Self>{
        if l.len()<4{return None}
        let total=length(l);
        if total<0.25{return None}
        let fine=resample(l,192);
        let mut best=(f32::MAX,0,191);
        for i in 0..30{for j in 162..192{
            let d=dist(fine[i],fine[j])+0.02*total*(i+191-j) as f32/60.;
            if d<best.0{best=(d,i,j);}
        }}
        let mut ring=fine[best.1..=best.2].to_vec();
        if dist(ring[0],ring[ring.len()-1])>gap*total{return None}
        ring.push(ring[0]);
        let mut poly=resample(&ring,129);
        poly.pop();
        for _ in 0..2{
            let old=poly.clone();
            for i in 0..128{
                let (a,b)=(old[(i+127)%128],old[(i+1)%128]);
                poly[i]=[0,1].map(|k|old[i][k]*0.5+(a[k]+b[k])*0.25);
            }
        }
        let (mut area,mut c)=(0.,[0.;2]);
        for i in 0..128{
            let (p,q)=(poly[i],poly[(i+1)%128]);
            let w=p[0]*q[1]-p[1]*q[0];
            area+=w*0.5;
            for k in 0..2{c[k]+=(p[k]+q[k])*w/6.;}
        }
        if area.abs()<0.004{return None}
        let c=c.map(|v|v/area);
        let area=area.abs();
        let half=(length(&poly)+dist(poly[127],poly[0]))*0.5;
        // A line scribbled over itself is a filled dot, not a volume.
        if total>half*2.*1.6 {return None}
        let thick=area/half;
        let mut s=Self{line,cut:false,b:bbox(&poly),poly,area,c,thick,axis:None};
        if half/thick>4.2{s.axis=s.centreline();}
        Some(s)
    }
    fn centreline(&self)->Option<(Vec<P2>,Vec<f32>)>{
        let n=self.poly.len();
        let (mut i,mut j,mut best)=(0,0,0.);
        for a in 0..n{for b in 0..a{
            let d=dist(self.poly[a],self.poly[b]);
            if d>best{best=d;i=b;j=a;}
        }}
        let mut one:Vec<P2>=self.poly[i..=j].to_vec();
        let mut two:Vec<P2>=self.poly[j..].iter().chain(&self.poly[..=i]).copied().collect();
        two.reverse();
        one=resample(&one,65);two=resample(&two,65);
        let mut mid:Vec<P2>=one.iter().zip(&two).map(|(a,b)|mix2(*a,*b,0.5)).collect();
        let edge=|p:P2|(0..n).map(|k|{
            let (a,b)=(self.poly[k],self.poly[(k+1)%n]);
            let d=[b[0]-a[0],b[1]-a[1]];
            let f=((p[0]-a[0])*d[0]+(p[1]-a[1])*d[1])/(d[0]*d[0]+d[1]*d[1]).max(1e-9);
            dist(p,mix2(a,b,f.clamp(0.,1.)))
        }).fold(f32::MAX,f32::min);
        // Around a bend the two sides have different lengths: recentre the line.
        for _ in 0..3{
            let old=mid.clone();
            for k in 2..63{mid[k]=[0,1].map(|c|(old[k-2][c]+old[k-1][c]+old[k][c]+old[k+1][c]+old[k+2][c])*0.2);}
        }
        // Stop one radius before each tip, where the round cap begins.
        let total=length(&mid);
        let r=mid[16..49].iter().map(|p|edge(*p)).sum::<f32>()/33.;
        let cut=(r/total).min(0.3);
        let axis:Vec<P2>=(0..33).map(|k|at(&mid,cut+(1.-2.*cut)*k as f32/32.)).collect();
        let raw:Vec<f32>=axis.iter().map(|p|edge(*p)).collect();
        let radii:Vec<f32>=(0..33usize).map(|k|{
            let v=&raw[k.saturating_sub(3)..(k+4).min(33)];
            v.iter().sum::<f32>()/v.len() as f32
        }).collect();
        // Only keep it if the tube really covers the drawing.
        let step=length(&axis)/32.;
        let cover=radii.iter().map(|r|2.*r*step).sum::<f32>()+PI*r*r;
        (total>5.*r && (0.78..1.25).contains(&(cover/self.area))).then_some((axis,radii))
    }
    /// Share of this shape's outline lying inside another one.
    fn within(&self,o:&Shape)->f32{
        self.poly.iter().filter(|p|contains(&o.poly,**p)).count() as f32/self.poly.len() as f32
    }
    fn touches(&self,o:&Shape)->f32{
        let d=self.poly.iter().step_by(2).flat_map(|p|o.poly.iter().step_by(2).map(|q|dist(*p,*q))).fold(f32::MAX,f32::min);
        if d>0.22{return 0.}
        self.within(o)+o.within(self)+0.01
    }
}

/// An outline drawn in several strokes that meet end to end becomes one line, kept at the number
/// of its longest stroke; the others are left empty so that numbers do not move.
/// Also gives, for each stroke, the number of the line it is now part of.
pub(crate) fn weld(ink:&Lines,apart:impl Fn(usize)->bool)->(Lines,Vec<usize>){
    let mut out=ink.clone();
    let mut lead:Vec<usize>=(0..ink.len()).collect();
    if ink.len()<2{return (out,lead)}
    let [l,t,r,b]=crate::sketch::bounds(ink);
    let near=0.055*(r-l).max(b-t);
    // Open strokes, long enough to be a piece of outline.
    let open:Vec<(usize,Vec<P2>)>=ink.iter().enumerate().filter(|(i,l)|l.len()>1&&!apart(*i)&&length(l)>2.*near&&dist(l[0],l[l.len()-1])>near.min(0.1*length(l)))
        .map(|(i,l)|(i,resample(l,l.len().max(160)))).collect();
    // The last bit of each end, from its tip: strokes may overshoot and cross.
    let tail=|k:usize,end:usize|{
        let l=&open[k].1;let n=l.len();
        let step=length(l)/(n-1) as f32;
        (0..n/3).map(move |i|(i,i as f32*step)).take_while(|v|v.1<=near).map(|(i,s)|(l[if end==0{i}else{n-1-i}],i,s)).collect::<Vec<_>>()
    };
    let mut meets:Vec<(f32,(usize,usize),(usize,usize),usize,usize)>=vec![];
    for a in 0..open.len()*2{for b in a+1..open.len()*2{
        let (p,q)=((a/2,a%2),(b/2,b%2));
        if p.0==q.0{continue}
        let tip=|(k,e):(usize,usize)|{let l=&open[k].1;l[if e==0{0}else{l.len()-1}]};
        if dist(tip(p),tip(q))>near*3.{continue}
        let other=tail(q.0,q.1);
        let best=tail(p.0,p.1).iter().flat_map(|u|other.iter().map(move |v|(dist(u.0,v.0)+0.3*(u.2+v.2),dist(u.0,v.0),u.1,v.1)))
            .filter(|v|v.1<=near).min_by(|a,b|a.0.total_cmp(&b.0));
        if let Some((cost,_,i,j))=best{meets.push((cost,p,q,i,j));}
    }}
    meets.sort_by(|a,b|a.0.total_cmp(&b.0));
    let mut next:HashMap<(usize,usize),((usize,usize),usize)>=HashMap::new();
    let mut cut:HashMap<(usize,usize),usize>=HashMap::new();
    for (_,p,q,i,j) in meets{
        if next.contains_key(&p)||next.contains_key(&q){continue}
        next.insert(p,(q,j));next.insert(q,(p,i));
        cut.insert(p,i);cut.insert(q,j);
    }
    let mut seen=vec![false;open.len()];
    // Chains with a free end first, then the loops.
    let starts:Vec<(usize,usize)>=(0..open.len()*2).map(|a|(a/2,a%2)).filter(|e|!next.contains_key(e)).chain((0..open.len()).map(|k|(k,0))).collect();
    for start in starts{
        if seen[start.0]{continue}
        let (mut at,mut line,mut mine,mut round)=(start,vec![],vec![],false);
        loop{
            let (k,e)=at;
            if seen[k]{round=true;break}
            seen[k]=true;mine.push(k);
            let l=&open[k].1;
            let c=|e:usize|cut.get(&(k,e)).copied().unwrap_or(0);
            let mut bit=l[c(0)..l.len()-c(1)].to_vec();
            if e==1{bit.reverse();}
            line.append(&mut bit);
            match next.get(&(k,1-e)){Some((n,_))=>at=*n,None=>break}
        }
        if mine.len()<2{continue}
        // One last gap, tiny next to the whole outline.
        round|=dist(line[0],line[line.len()-1])<0.02*length(&line);
        if round{line.push(line[0]);}
        else if dist(line[0],line[line.len()-1])>0.1*length(&line){continue}
        let Some(all)=Shape::new(0,&line,0.24) else{continue};
        // Several whole shapes that touch stay apart: two legs side by side, or almost one over
        // the other, whose surfaces cancel out.
        let own:Vec<f32>=mine.iter().filter_map(|&k|Shape::new(0,&open[k].1,0.24).map(|s|s.area)).collect();
        if own.len()==mine.len()&&(!round||all.area<0.6*own.iter().copied().fold(0.,f32::max)){continue}
        let main=mine.iter().map(|&k|open[k].0).max_by(|&a,&b|length(&ink[a]).total_cmp(&length(&ink[b]))).unwrap();
        for &k in &mine{out[open[k].0].clear();lead[open[k].0]=main;}
        out[main]=line;
    }
    (out,lead)
}

pub struct Part{
    pub verts:Vec<V3>,
    pub tris:Vec<[u32;3]>,
    pub mask:Mask,
    /// The single bone that carries it (models transferred from the library).
    pub bone:Option<usize>,
    /// Sharp edges to draw.
    pub creases:Vec<Vec<V3>>,
    pub label:u16,
    /// The shape of the drawing it comes from (see paint.rs).
    pub piece:u32,
    pub dark:bool,
    /// Middle of the volume, to find its depth at a joint.
    pub axis:Vec<V3>,
}
pub struct Solid{
    pub parts:Vec<Part>,
    pub details:Vec<Vec<(V3,Option<usize>)>>,
    pub pivots:Vec<V3>,
    /// Ends of the bones, when the model has its own skeleton.
    pub ends:Option<Vec<V3>>,
    /// Height of the figure compared with a drawn one.
    pub unit:f32,
    /// Step in depth, inside one volume, that shows as a line.
    pub jump:f32,
    /// Ends of the bones in space, for the parts drawn apart (see pieces.rs).
    pub tips:Vec<V3>,
    /// Bones of these parts, each with the one that carries it, in that order.
    pub extra:Vec<(usize,usize)>,
    /// Open wings move the arms; how many joints the body itself has.
    pub arms:bool,
    pub base:usize,
    /// How far from the middle each added part begins.
    pub seats:Vec<f32>,
    /// The profile also shows the wings folded.
    pub fold:bool,
}

/// The bones of a free skeleton that carry a shape. `body` is the bone of the body itself: what
/// hangs from it turns whole.
fn carried(o:&Object3D,s:&Shape,among:&[usize],body:Option<usize>)->Vec<usize>{
    // A bone that only begins in a shape, like a leg in the body, does not carry it.
    let within=|b:usize|{let [p,q]=o.anatomy.ends(b);(0..=10).filter(|k|contains(&s.poly,mix2(p,q,*k as f32/10.))).count()>if o.anatomy.bones[b].fold.is_some(){7}else{4}};
    let mine:Vec<usize>=among.iter().copied().filter(|&b|within(b)).collect();
    let v=o.anatomy.covered(&|p|contains(&s.poly,p),s.b,if mine.is_empty(){among}else{&mine});
    let other=v.iter().filter(|b|Some(b.0)!=body).map(|b|b.1).sum::<f32>();
    let v:Vec<_>=v.into_iter().filter(|b|other<0.4||Some(b.0)!=body).collect();
    let most=v.iter().map(|b|b.1).fold(0.,f32::max);
    v.into_iter().filter(|b|b.1>0.12*most).map(|b|b.0).collect()
}
/// The joints of a free skeleton in space, once the volumes that hang from it are known.
fn free_joints(o:&Object3D,s:&mut Solid){
    use crate::anatomy::{unslot,SLOTS};
    let a=&o.anatomy;
    s.pivots=vec![[0.;3];SLOTS];
    s.tips=vec![[0.;3];SLOTS];
    s.base=1;
    s.extra=a.carriers();
    // The body first, then each joint in the middle of the limb that it moves.
    for j in std::iter::once(0).chain(s.extra.iter().map(|e|e.0)){
        let (b,_)=unslot(j).unwrap();
        for (list,p) in [(&mut s.pivots,a.point(b)),(&mut s.tips,a.tip(b))]{
            let z=s.parts.iter().filter(|q|q.mask.has(j)).flat_map(|q|&q.axis).min_by(|u,v|dist([u[0],u[1]],[p[0],p[1]]).total_cmp(&dist([v[0],v[1]],[p[0],p[1]]))).map_or(0.,|q|q[2]);
            list[j]=[p[0],p[1],z];
        }
    }
    // Nothing drawn for a bone: it stays in the plane of the one that carries it.
    for (j,on) in s.extra.clone(){
        if s.parts.iter().all(|q|!q.mask.has(j)){
            let z=s.tips[on][2];s.pivots[j][2]=z;s.tips[j][2]=z;
        }
    }
}

/// Rest position of the joints and end of each bone, in the plane of the drawing.
fn bones(o:&Object3D)->Option<(Vec<V3>,Vec<V3>)>{
    if o.anatomy.free(){return Some((vec![],vec![]))}
    if o.anatomy.active(){
        return Some(((0..16).map(|i|o.anatomy.point(i)).collect(),
            crate::anatomy::END.iter().map(|&i|o.anatomy.point(i)).collect()))
    }
    let t=o.template()?;
    if t.bones.len()<16{return None}
    let p:Vec<V3>=t.bones.iter().take(16).enumerate().map(|(i,b)|o.shape.get(i).map_or(b.pivot,|a|a.apply(b.pivot))).collect();
    let e=(0..16).map(|i|match i{
        0=>p[1],1=>p[2],2|4|5|7|8|10|11|13|14=>p[i+1],3=>[p[3][0],3.825,0.],_=>add(p[i],[0.,-0.35,0.])
    }).collect();
    Some((p,e))
}
fn seg_dist(p:P2,a:V3,b:V3)->f32{
    let (a,b)=([a[0],a[1]],[b[0],b[1]]);
    let l=dist(a,b).max(1e-4);
    let f=((p[0]-a[0])*(b[0]-a[0])+(p[1]-a[1])*(b[1]-a[1]))/(l*l);
    dist(p,mix2(a,b,f.clamp(0.,1.)))
}
fn seg_dist3(p:V3,a:V3,b:V3)->f32{
    let d=sub(b,a);
    let f=dot(sub(p,a),d)/dot(d,d).max(1e-6);
    len(sub(p,add(a,mul(d,f.clamp(0.,1.)))))
}

const RING:usize=36;
pub(crate) fn rings(rows:&[Vec<V3>],caps:[V3;2])->(Vec<V3>,Vec<[u32;3]>){
    let n=rows[0].len() as u32;
    let mut v:Vec<V3>=rows.iter().flatten().copied().collect();
    let mut t=vec![];
    for r in 0..rows.len() as u32-1{for k in 0..n{
        let (a,b)=(r*n+k,r*n+(k+1)%n);
        t.push([a,b,b+n]);t.push([a,b+n,a+n]);
    }}
    let last=(rows.len() as u32-1)*n;
    let base=v.len() as u32;
    v.extend(caps);
    for k in 0..n{
        t.push([base,(k+1)%n,k]);
        t.push([base+1,last+k,last+(k+1)%n]);
    }
    (v,t)
}
fn sweep(path:&[V3],radii:&[f32])->(Vec<V3>,Vec<[u32;3]>){
    let n=path.len();
    let dir=|i:usize|normalize(sub(path[(i+1).min(n-1)],path[i.saturating_sub(1)]));
    let mut rows=vec![];
    let d=dir(0);
    let mut side=normalize(cross(d,if d[2].abs()<0.8{[0.,0.,1.]}else{[1.,0.,0.]}));
    let mut ring=|c:V3,d:V3,r:f32|{
        side=normalize(sub(side,mul(d,dot(side,d))));
        let up=cross(d,side);
        rows.push((0..20).map(|k|{
            let a=TAU*k as f32/20.;
            add(c,add(mul(side,r*a.cos()),mul(up,r*a.sin())))
        }).collect::<Vec<_>>());
    };
    for k in 1..5{let a=PI*0.5*k as f32/5.;ring(sub(path[0],mul(d,radii[0]*a.cos())),d,radii[0]*a.sin());}
    for i in 0..n{ring(path[i],dir(i),radii[i]);}
    let e=dir(n-1);
    for k in (1..5).rev(){let a=PI*0.5*k as f32/5.;ring(add(path[n-1],mul(e,radii[n-1]*a.cos())),e,radii[n-1]*a.sin());}
    rings(&rows,[sub(path[0],mul(d,radii[0])),add(path[n-1],mul(e,radii[n-1]))])
}
/// Horizontal slices: (height, left, right, front, back).
fn loft(slices:&[[f32;5]],square:f32)->(Vec<V3>,Vec<[u32;3]>){
    let soft=|v:f32|v.signum()*v.abs().powf(square);
    let rows:Vec<Vec<V3>>=slices.iter().map(|&[y,l,r,f,b]|(0..RING).map(|k|{
        let a=TAU*k as f32/RING as f32;
        [(l+r)*0.5+(r-l)*0.5*soft(a.cos()),y,(f+b)*0.5+(b-f)*0.5*soft(a.sin())]
    }).collect()).collect();
    let cap=|s:&[f32;5]|[(s[1]+s[2])*0.5,s[0],(s[3]+s[4])*0.5];
    rings(&rows,[cap(&slices[0]),cap(&slices[slices.len()-1])])
}

type Mesh=(Vec<V3>,Vec<[u32;3]>,Vec<V3>);
/// One closed line turned into a volume at depth `z`; a closed line of the side view
/// at the same height gives its thickness. Returns the mesh and its middle line.
pub(crate) fn volume(l:&[P2],side:&[Vec<P2>],z:f32,unit:f32,round:f32,strength:f32)->Option<Mesh>{
    let k=7.65/unit;
    let up=|l:&[P2]|l.iter().map(|p|[p[0]*k,p[1]*k]).collect::<Vec<P2>>();
    let s=Shape::new(0,&up(l),0.24).filter(|s|s.area>0.012)?;
    let lines:Vec<Vec<P2>>=side.iter().map(|l|up(l)).collect();
    let shapes=lines.iter().enumerate().filter_map(|(i,l)|Shape::new(i,l,0.45)).collect();
    let side=Side{lines,shapes};
    let other=side.matching(&s).map(|i|&side.shapes[i]);
    let depth=|y:f32,c:f32,d:f32|{
        let Some(p)=other else{return (c,d)};
        let q=p.b[1]+(y-s.b[1])/(s.b[3]-s.b[1])*(p.b[3]-p.b[1]);
        span(&p.poly,q).map_or((c,d),|(a,b,_)|(c+((a+b)*0.5-c)*strength,d+((b-a)*0.5-d)*strength))
    };
    let z=z*k;
    let (v,t,axis)=if let Some((axis,radii))=&s.axis{
        let path:Vec<V3>=axis.iter().map(|p|[p[0],p[1],depth(p[1],z,0.).0]).collect();
        let (v,t)=sweep(&path,radii);(v,t,path)
    }else{
        let mut slices=vec![];let mut waste=(0.,0.);
        for i in 1..32{
            let y=(s.b[3]+s.b[1])*0.5+(s.b[3]-s.b[1])*0.5*(PI*i as f32/32.).cos();
            let Some((a,b,fill))=span(&s.poly,y) else{continue};
            waste.0+=b-a-fill;waste.1+=b-a;
            let w=(b-a)*0.5*(2.4*s.thick/(s.b[2]-s.b[0])).min(1.);
            let (c,d)=depth(y,z,w*0.9);
            slices.push([y,a,b,c-d,c+d]);
        }
        if slices.len()<6{return None}
        let (v,t)=if waste.0>0.1*waste.1{
            let (v,t)=crate::ink::puff(&s.poly,round);
            (v.into_iter().map(|p|[p[0],p[1],p[2]*0.85+z]).collect(),t)
        }else{loft(&slices,(1.-(0.65-round)*0.65).clamp(0.55,1.15))};
        (v,t,vec![[s.c[0],s.c[1],depth(s.c[1],z,0.).0]])
    };
    let down=|v:Vec<V3>|v.into_iter().map(|p|mul(p,1./k)).collect::<Vec<V3>>();
    Some((down(v),t,down(axis)))
}

/// The side view, in model units: x is the depth (front negative), y the height.
struct Side{lines:Vec<Vec<P2>>,shapes:Vec<Shape>}
/// Middle of the body, half height and scale of a side drawing.
pub(crate) fn side_frame(lines:&Lines)->Option<(f32,f32,f32)>{
        let [l,t,r,b]=crate::sketch::bounds(lines);
        let h=b-t;
        if lines.is_empty()||h<=0.||r<=l{return None}
        // The standing leg marks the middle; a long nose would skew the whole box.
        let level=t+h*0.78;
        let mut legs:Vec<f32>=lines.iter().flat_map(|l|l.windows(2)).filter(|w|(w[0][1]>level)!=(w[1][1]>level))
            .map(|w|w[0][0]+(w[1][0]-w[0][0])*(level-w[0][1])/(w[1][1]-w[0][1])).collect();
        legs.sort_by(f32::total_cmp);
        let spine=if legs.len()>1{(legs[0]+legs[legs.len()-1])*0.5}else{(l+r)*0.5};
        Some((spine,(t+b)*0.5,7.65/h))
}
impl Side{
    fn new(lines:&Lines)->Self{
        let Some((spine,mid,k))=side_frame(lines) else{return Self{lines:vec![],shapes:vec![]}};
        let lines:Vec<Vec<P2>>=lines.iter().filter(|l|l.len()>1).map(|l|l.iter().map(|p|[(spine-p[0])*k,(mid-p[1])*k]).collect()).collect();
        let shapes=lines.iter().enumerate().filter_map(|(i,l)|Shape::new(i,l,0.45)).collect();
        Self{lines,shapes}
    }
    fn matching(&self,s:&Shape)->Option<usize>{
        let h=(s.b[3]-s.b[1]).max(0.6);
        self.shapes.iter().enumerate().filter(|(_,p)|{
            let common=s.b[3].min(p.b[3])-s.b[1].max(p.b[1]);
            common>0.45*(s.b[3].max(p.b[3])-s.b[1].min(p.b[1]))
        }).map(|(i,p)|(i,((s.b[1]-p.b[1]).abs()+(s.b[3]-p.b[3]).abs())*0.5/h+0.6*(s.thick/p.thick).ln().abs()))
        .filter(|v|v.1<1.15).min_by(|a,b|a.1.total_cmp(&b.1)).map(|v|v.0)
    }
}

/// Everything the volume of a drawn object depends on.
pub fn key(o:&Object3D)->Option<u64>{
    use std::hash::{Hash,Hasher};
    let mut h=crate::motion::Mix(0);
    crate::motion::outline(o,&mut h);
    serde_json::to_vec(&(o.roundness,o.depth_zones,o.profile_strength,&o.anatomy,&o.template)).ok()?.hash(&mut h);
    serde_json::to_vec(&(&o.shape,o.side.as_ref().map(|s|&s.places),o.folded,o.link.is_some().then_some((&o.style,&o.edits,&o.added,o.blank_face)))).ok()?.hash(&mut h);
    crate::mouth::key(o,&mut h);
    Some(h.finish())
}
pub fn build(o:&Object3D)->Option<Rc<Solid>>{
    thread_local!{static CACHE:RefCell<HashMap<u64,Option<Rc<Solid>>>>=RefCell::new(HashMap::new());}
    let key=key(o)?;
    CACHE.with(|c|{
        if let Some(s)=c.borrow().get(&key){return s.clone()}
        let s=match &o.link{Some(l)=>crate::transfer::build(o,l),None if o.sideways()=>crate::mouth::shut(o).as_ref().map_or_else(||profile::build(o),profile::build).or_else(||assemble(o)),None=>assemble(o)}.map(|mut s|{crate::mouth::open(o,&mut s);Rc::new(s)});
        let mut c=c.borrow_mut();
        if c.len()>120{c.clear();}
        c.insert(key,s.clone());
        s
    })
}

fn assemble(o:&Object3D)->Option<Solid>{
    let (mut pivots,ends)=bones(o)?;
    let strength=o.profile_strength.unwrap_or(1.).clamp(0.,1.);
    let mut shapes:Vec<Shape>=o.ink.iter().enumerate().filter_map(|(i,l)|Shape::new(i,l,0.24)).filter(|s|s.area>0.04).collect();
    shapes.sort_by(|a,b|b.area.total_cmp(&a.area));
    let quad=o.anatomy.kind==2;
    // The body: the biggest shape near the middle that isn't a limb.
    let torso=if quad{0}else{
        let score=|i:usize|shapes[i].area*shapes.iter().enumerate().filter(|(j,s)|*j!=i && s.touches(&shapes[i])>0. && s.within(&shapes[i])<0.97).count() as f32;
        (0..shapes.len()).filter(|&i|{let s=&shapes[i];s.b[3]<3.4 && s.b[1]<0.9 && s.b[3]>0. && s.c[0].abs()<1.1})
            .max_by(|&a,&b|score(a).total_cmp(&score(b))).unwrap_or(0)
    };
    if shapes.is_empty(){return None}
    shapes[torso].axis=None;
    let top=shapes[torso].b[3];
    let head=if quad{None}else{
        shapes.iter().enumerate().filter(|(i,s)|*i!=torso && s.axis.is_none() && s.c[1]>top-0.1 && (s.c[0]-shapes[torso].c[0]).abs()<1.)
            .map(|(i,_)|i).next()
    };
    // Shapes drawn inside another one are details (eyes, buttons, visor), except a muzzle.
    let mut muzzle=None;
    let mut keep=vec![true;shapes.len()];
    for i in 0..shapes.len(){
        let s=&shapes[i];
        for (j,big) in shapes.iter().enumerate().take(i){
            let limit=if s.axis.is_some(){0.97}else{0.8};
            let inside=s.within(big);
            if !keep[j]||inside<0.4{continue}
            let [l,b,r,t]=s.b;
            if Some(j)==head && r-l>1.1*(t-b) && s.area>0.1*big.area && s.area<0.65*big.area
                && s.c[1]<big.c[1]-0.1*(big.b[3]-big.b[1]) && (s.c[0]-big.c[0]).abs()<0.25*(big.b[2]-big.b[0]){
                if muzzle.is_none(){muzzle=Some(i);keep[i]=false;}
            }
            if inside>=limit{keep[i]=false;}
        }
    }
    // A single outline with details inside is handled by the relief instead.
    let volumes:Vec<usize>=(0..shapes.len()).filter(|&i|keep[i]).collect();
    if volumes.len()<3{return None}
    let (mut loose,mut total)=(0.,0.);
    for (i,l) in o.ink.iter().enumerate(){
        let n=length(l);total+=n;
        if shapes.iter().any(|s|s.line==i){continue}
        let out=l.iter().filter(|p|!volumes.iter().any(|&v|contains(&shapes[v].poly,**p))).count();
        loose+=n*out as f32/l.len() as f32;
    }
    if loose>0.25*total{return None}

    // Which limb does each shape belong to? Start from the body and follow contacts.
    let free=o.anatomy.free();
    let vote=|s:&Shape|{
        if free{return None}
        let mut votes=[0f32;6];
        let [l,b,r,t]=s.b;
        for a in 0..14{for c in 0..14{
            let p=[l+(r-l)*(a as f32+0.5)/14.,b+(t-b)*(c as f32+0.5)/14.];
            if !contains(&s.poly,p){continue}
            let near=(0..16).min_by(|&i,&j|seg_dist(p,pivots[i],ends[i]).total_cmp(&seg_dist(p,pivots[j],ends[j]))).unwrap();
            votes[GROUPS.iter().position(|g|g.contains(&near)).unwrap()]+=1.;
        }}
        let sum:f32=votes.iter().sum();
        (0..6).max_by(|&a,&b|votes[a].total_cmp(&votes[b])).filter(|&g|votes[g]>0.62*sum)
    };
    let mut group:Vec<Option<usize>>=vec![None;shapes.len()];
    let mut parent=vec![usize::MAX;shapes.len()];
    let mut order=vec![torso];
    group[torso]=if quad{vote(&shapes[torso])}else{Some(TORSO)};
    let mut waiting:Vec<usize>=volumes.iter().copied().filter(|&i|i!=torso).collect();
    // The head and the limbs hang from the body even when a gap was left in the drawing.
    let mut body=shapes[torso].clone();
    body.b=[body.b[0],body.b[1],body.b[2],body.b[3]];
    if let Some(h)=head{
        waiting.retain(|&i|i!=h);order.push(h);group[h]=Some(HEAD);parent[h]=torso;
    }
    while !waiting.is_empty(){
        let mut best=(0.,0,torso);
        for (w,&i) in waiting.iter().enumerate(){for &j in &order{
            // Long limbs hang from the body first, small pieces from the closest limb.
            let bonus=if j==torso && shapes[i].axis.is_some(){1.}else{0.};
            let t=shapes[i].touches(&shapes[j]);
            if t>0. && t+bonus+shapes[i].area*0.1>best.0{best=(t+bonus+shapes[i].area*0.1,w,j);}
        }}
        let i=waiting.remove(best.1);
        let j=best.2;
        order.push(i);
        if best.0>0.{parent[i]=j;}
        let s=&shapes[i];
        group[i]=if j!=torso && best.0>0. && group[j].is_some_and(|g|g!=TORSO){group[j]}
        else if let (Some((axis,_)),false)=(&s.axis,quad||free){
            let near=|p:P2|body.poly.iter().map(|q|dist(p,*q)).fold(f32::MAX,f32::min)*if contains(&body.poly,p){-1.}else{1.};
            let (a,z)=(axis[0],axis[32]);
            let root=if near(a)<near(z){a}else{z};
            let right=s.c[0]>body.c[0];
            if root[1]>body.b[3]-0.15 && (s.c[0]-body.c[0]).abs()<0.3{Some(TORSO)}
            else if root[1]<body.b[1]+0.36*(body.b[3]-body.b[1]) && s.b[1]<body.b[1]{Some(if right{4}else{5})}
            else{Some(if right{2}else{3})}
        }else{vote(s)};
    }

    let side=if strength>0.{Side::new(&o.profile)}else{Side::new(&vec![])};
    let gain=|y:f32|{
        let u=((0.5-y/7.65-0.16)*3.).clamp(0.,2.);
        let j=(u as usize).min(1);
        1.+o.depth_zones[j]*(1.-u+j as f32)+o.depth_zones[j+1]*(u-j as f32)
    };
    let square=(1.-(0.65-o.roundness)*0.65).clamp(0.55,1.15);
    let own:Vec<Mask>=if free{
        let all:Vec<usize>=(0..o.anatomy.bones.len()).collect();
        let main=carried(o,&shapes[torso],&all,None);
        let trunk=o.anatomy.covered(&|p|contains(&shapes[torso].poly,p),shapes[torso].b,&all).into_iter().max_by(|a,b|a.1.total_cmp(&b.1)).map(|b|b.0);
        let bits=|v:Vec<usize>|v.into_iter().map(crate::anatomy::slot).collect::<Mask>().or_main();
        (0..shapes.len()).map(|i|bits(if i==torso{main.clone()}else{carried(o,&shapes[i],&all,trunk)})).collect()
    }else{vec![]};
    let mut parts:Vec<Part>=vec![];
    let mut made:Vec<Option<usize>>=vec![None;shapes.len()];
    let mut taken=vec![false;side.shapes.len()];
    let mut head_mid=0.;
    let mut head_rows:Vec<[f32;5]>=vec![];
    let mut arm_side:Option<Vec<P2>>=None;
    // Side-view shapes of the body, head and main limbs, before looking for fingers.
    let mut found:Vec<Option<usize>>=vec![None;shapes.len()];
    for &i in &order{
        let finger=parent[i]!=usize::MAX && parent[i]!=torso && matches!(group[i],Some(2|3));
        if finger{continue}
        found[i]=side.matching(&shapes[i]);
        // A side view made of one outline gives the depth of the body and the head.
        if found[i].is_none() && (i==torso||Some(i)==head){
            found[i]=side.shapes.iter().position(|p|p.b[3]-p.b[1]>5.5);
        }
        if let Some(k)=found[i]{taken[k]=true;}
    }
    for &i in &order{
        let s=&shapes[i];
        let g=group[i];
        let child=parent[i]!=usize::MAX && parent[i]!=torso;
        // Depth of the volume this one is attached to, at the contact.
        let base=if parent[i]==usize::MAX{0.}else{made[parent[i]].map_or(0.,|k|{
            let near=if let Some((axis,_))=&s.axis{
                let end=|p:P2|parts[k].axis.iter().map(|q|dist(p,[q[0],q[1]])).fold(f32::MAX,f32::min);
                if end(axis[0])<end(axis[32]){axis[0]}else{axis[32]}
            }else{s.c};
            parts[k].axis.iter().min_by(|a,b|dist([a[0],a[1]],near).total_cmp(&dist([b[0],b[1]],near))).map_or(0.,|q|q[2])
        })};
        let base=if parent[i]==torso{base*strength}else{base};
        let lateral=if quad{
            let depth=shapes[torso].thick*0.42;
            match g{Some(2|4)=>-depth,Some(3|5)=>depth,_=>0.}
        }else{0.};
        let matched=found[i].map(|k|&side.shapes[k]);
        let mesh;let line:Vec<V3>;
        if let Some((axis,radii))=&s.axis{
            let mut axis=axis.clone();let mut radii=radii.clone();
            // From the attached end to the free end.
            let flip=if child{
                let k=made[parent[i]].unwrap();
                let end=|p:P2|parts[k].axis.iter().map(|q|dist(p,[q[0],q[1]])).fold(f32::MAX,f32::min);
                end(axis[32])<end(axis[0])
            }else{axis[32][1]>axis[0][1]};
            if flip{axis.reverse();radii.reverse();}
            let mut path:Vec<V3>=axis.iter().map(|p|[p[0],p[1],if child{base}else{0.}+lateral]).collect();
            let mut goal=None;
            if child && matches!(g,Some(2|3)){
                // Fingers: open them forwards like the ones of the side view.
                if let Some(arm)=&arm_side{
                    let tip=arm[32];
                    let mut hands:Vec<Vec<P2>>=side.shapes.iter().enumerate().filter(|(k,_)|!taken[*k]).filter_map(|(_,p)|{
                        let (a,_)=p.axis.as_ref()?;
                        let mut a=a.clone();
                        if dist(a[32],tip)<dist(a[0],tip){a.reverse();}
                        (dist(a[0],tip)<0.55).then_some(a)
                    }).collect();
                    hands.sort_by(|a,b|b[32][1].total_cmp(&a[32][1]));
                    let mut mine:Vec<usize>=order.iter().copied().filter(|&k|parent[k]==parent[i] && shapes[k].axis.is_some()).collect();
                    let free=|k:usize|{let (a,_)=shapes[k].axis.as_ref().unwrap();
                        let q=axis[0];if dist(a[0],q)<dist(a[32],q){a[32][1]}else{a[0][1]}};
                    mine.sort_by(|&a,&b|free(b).total_cmp(&free(a)));
                    if !hands.is_empty(){
                        let rank=mine.iter().position(|&k|k==i).unwrap_or(0) as f32/(mine.len().max(2)-1) as f32;
                        let h=&hands[(rank*(hands.len()-1) as f32).round() as usize];
                        goal=Some((0..33).map(|k|[axis[k][0],axis[k][1],base+h[k][0]-h[0][0]]).collect::<Vec<V3>>());
                    }
                }
            }else if let Some(p)=matched{
                if let Some((q,_))=&p.axis{
                    let mut q=q.clone();
                    if q[32][1]>q[0][1]{q.reverse();}
                    // Heights come from the side path, widths from the front one: seen
                    // from the front or from the side, the limb follows its drawing.
                    let (a,b)=(axis[0][1],axis[32][1]);
                    let (lo,hi)=q.iter().fold((f32::MAX,f32::MIN),|v,p|(v.0.min(p[1]),v.1.max(p[1])));
                    if a-b>0.55*length(&axis){
                        goal=Some(q.iter().map(|p|{
                            let y=b+(p[1]-lo)/(hi-lo).max(0.01)*(a-b);
                            let k=(0..32).find(|&k|axis[k+1][1]<=y).unwrap_or(31);
                            let f=((axis[k][1]-y)/(axis[k][1]-axis[k+1][1]).max(0.001)).clamp(0.,1.);
                            [axis[k][0]+(axis[k+1][0]-axis[k][0])*f,y,p[0]]
                        }).collect());
                    }
                    if matches!(g,Some(2|3)){arm_side=Some(q);}
                }else{
                    goal=Some(axis.iter().map(|a|[a[0],a[1],span(&p.poly,a[1]).map_or(p.c[0],|v|(v.0+v.1)*0.5)]).collect());
                }
            }
            if let Some(goal)=goal{for (a,b) in path.iter_mut().zip(goal){*a=lerp(*a,b,strength);}}
            for p in &mut path{p[2]*=gain(p[1]);}
            // Evenly spaced along the 3D path, with a light smoothing.
            for _ in 0..3{let old=path.clone();for k in 1..32{path[k]=add(mul(old[k],0.5),mul(add(old[k-1],old[k+1]),0.25));}}
            mesh=sweep(&path,&radii);line=path;
        }else{
            let [_,b,_,t]=s.b;
            let ear=g==Some(HEAD)&&Some(i)!=head;
            let foot=child&&matches!(g,Some(4|5))&&!quad;
            let mut slices:Vec<[f32;5]>=vec![];
            let mut waste=(0.,0.);
            for k in 1..32{
                let y=(t+b)*0.5+(t-b)*0.5*(PI*k as f32/32.).cos();
                let Some((l,r,fill))=span(&s.poly,y) else{continue};
                waste.0+=(r-l-fill)*(PI*k as f32/32.).sin();waste.1+=(r-l)*(PI*k as f32/32.).sin();
                let w=(r-l)*0.5*(2.4*s.thick/(s.b[2]-s.b[0])).min(1.);
                let k0=if ear{0.3}else if Some(i)==head{0.95}else if i==torso{0.76}else{0.9};
                let mut c=base-if foot{0.4*w}else{0.};
                let mut d=w*k0*if foot{1.2}else{1.};
                if let Some(p)=matched{
                    let q=if p.b[3]-p.b[1]>5.5{y}else{p.b[1]+(y-b)/(t-b)*(p.b[3]-p.b[1])};
                    if let Some((f,e,_))=span(&p.poly,q){
                        c+=((f+e)*0.5-c)*strength;d+=((e-f)*0.5-d)*strength;
                    }
                }
                slices.push([y,l,r,c-d,c+d]);
            }
            if slices.len()<6{return None}
            if Some(i)==head{
                // Keep the skull round; whatever sticks out in front is the muzzle.
                let mut upper:Vec<f32>=slices.iter().filter(|v|v[0]>s.c[1]).map(|v|(v[3]+v[4])*0.5).collect();
                upper.sort_by(f32::total_cmp);
                head_mid=upper[upper.len()/2];
                let back=slices.iter().map(|v|v[4]-head_mid).fold(0.,f32::max);
                for v in &mut slices{
                    let r=(v[4]-head_mid).max(0.25*back*((v[2]-v[1])/(s.b[2]-s.b[0])));
                    v[4]=head_mid+r;v[3]=v[3].max(head_mid-r*1.12);
                }
                head_rows=slices.clone();
            }
            // Freehand steps would show as folds on the volume.
            for _ in 0..3{let old=slices.clone();for k in 1..slices.len()-1{for j in 3..5{slices[k][j]=old[k][j]*0.5+(old[k-1][j]+old[k+1][j])*0.25;}}}
            if waste.0>0.1*waste.1||quad&&i==torso{
                let (v,t)=crate::ink::puff(&s.poly,o.roundness);
                let k=if ear{0.35}else{0.85};
                mesh=(v.into_iter().map(|p|[p[0],p[1],(p[2]*k+base)*gain(p[1])]).collect(),t);
                line=vec![[s.c[0],s.c[1],base]];
            }else{
                for v in &mut slices{let k=gain(v[0]);v[3]*=k;v[4]*=k;}
                line=slices.iter().map(|v|[(v[1]+v[2])*0.5,v[0],(v[3]+v[4])*0.5]).collect();
                mesh=loft(&slices,if ear{1.}else{square});
            }
        }
        let mask=match g{
            _ if free=>own[i],
            None=>ALL,
            Some(g @ 2..=5) if child && !quad=>Mask::bit(GROUPS[g][2]),
            Some(g)=>GROUPS[g].iter().copied().collect(),
        };
        // Fingers and hands join the arm without a seam, like the drawn silhouette.
        let label=if child && (matches!(g,Some(2..=5))||free&&s.axis.is_some()&&g!=Some(HEAD)){parts[made[parent[i]].unwrap()].label}else{parts.len() as u16+1};
        made[i]=Some(parts.len());
        parts.push(Part{piece:crate::paint::LINE+shapes[i].line as u32,verts:mesh.0,tris:mesh.1,mask,label,dark:false,bone:None,creases:vec![],axis:line});
    }

    // Muzzle and nose.
    let mut nose_line=None;
    if let Some(h)=head.filter(|_|!head_rows.is_empty()){
        let hs=&shapes[h];
        let skull=|y:f32|{
            let k=head_rows.iter().position(|v|v[0]<=y).unwrap_or(head_rows.len()-1);
            head_rows[k][3]
        };
        let low=hs.b[1]-0.12;
        let high=hs.b[3];
        // Small dark tip of the nose, in front of everything else.
        let headline=|l:&Vec<P2>|{let b=bbox(l);b[3]-b[1]>5.5 || b[1]>low-0.25 && b[3]<high+0.2 && (b[1]+b[3])*0.5>low};
        let tip=side.lines.iter().map(|l|(bbox(l),l)).filter(|(b,l)|headline(l) && b[2]-b[0]<0.8 && b[3]-b[1]<0.6
            && b[0]<side.lines.iter().filter(|k|!std::ptr::eq(*k,*l)&&headline(k)).map(|k|bbox(k)[0]).fold(f32::MAX,f32::min))
            .map(|v|v.0).next();
        let front=|y:f32|side.lines.iter().filter(|l|headline(l) && tip!=Some(bbox(l))).flat_map(|l|l.windows(2))
            .filter(|w|(w[0][1]>y)!=(w[1][1]>y)).map(|w|w[0][0]+(w[1][0]-w[0][0])*(y-w[0][1])/(w[1][1]-w[0][1])).fold(f32::MAX,f32::min);
        let ys:Vec<f32>=(0..=60).map(|k|low+(high-low)*k as f32/60.).filter(|&y|{let f=front(y);f<f32::MAX && f<skull(y)-0.12}).collect();
        let bump=(ys.len()>3).then(||(ys[0],ys[ys.len()-1]));
        if muzzle.is_some()||bump.is_some(){
            let hw=(hs.b[2]-hs.b[0])*0.5;
            let (b,t)=muzzle.map_or_else(||bump.unwrap(),|m|(shapes[m].b[1],shapes[m].b[3]));
            let mut slices=vec![];
            for k in 1..24{
                let u=(PI*k as f32/24.).cos();
                let y=(t+b)*0.5+(t-b)*0.5*u;
                let (l,r)=match muzzle{
                    Some(m)=>match span(&shapes[m].poly,y){Some(v)=>(v.0,v.1),None=>continue},
                    None=>{let w=0.5*hw*(1.-u*u).sqrt();(hs.c[0]-w,hs.c[0]+w)}
                };
                let auto=skull(y)-0.32*hw*(1.-u*u).sqrt();
                let f=match bump{
                    Some((lo,hi))=>{
                        let q=lo+(y-b)/(t-b)*(hi-lo);
                        let f=front(q);
                        auto+(if f<f32::MAX{f}else{auto}-auto)*strength
                    }
                    None=>auto
                };
                slices.push([y,l,r,f.min(head_mid-0.05),2.*head_mid-f.min(head_mid-0.05)]);
            }
            for _ in 0..3{let old=slices.clone();for k in 1..slices.len()-1{slices[k][3]=old[k][3]*0.5+(old[k-1][3]+old[k+1][3])*0.25;}}
            // The back half stays inside the skull.
            for v in &mut slices{let k=gain(v[0]);v[3]*=k;v[4]=head_mid*k+0.1;}
            let rows:Vec<Vec<V3>>=slices.iter().map(|v|(0..RING).map(|k|{
                let a=TAU*k as f32/RING as f32;
                let z=if a.sin()<0.{(v[3]-head_mid)*-a.sin()}else{0.38*(hs.b[2]-hs.b[0])*0.5*a.sin()};
                [(v[1]+v[2])*0.5+(v[2]-v[1])*0.5*a.cos(),v[0],head_mid+z]
            }).collect()).collect();
            let end=|v:&[f32;5]|[(v[1]+v[2])*0.5,v[0],head_mid];
            let mesh=rings(&rows,[end(&slices[0]),end(&slices[slices.len()-1])]);
            let deepest=slices.iter().map(|v|v[3]).fold(0.,f32::min);
            let label=parts.len() as u16+1;
            parts.push(Part{piece:crate::paint::LINE+shapes[muzzle.unwrap_or(h)].line as u32,verts:mesh.0,tris:mesh.1,mask:Mask::bit(3),label,dark:false,bone:None,creases:vec![],axis:vec![]});
            // The nose drawn on the front view, at the depth of the side view.
            if let Some(tip)=tip{
                let nose=o.ink.iter().map(|l|(bbox(l),l)).filter(|(a,_)|{
                    let w=a[2]-a[0];
                    ((a[0]+a[2])*0.5-hs.c[0]).abs()<0.2*hw && w<0.55*hw && a[3]-a[1]>0.22*w && a[1]>b-0.05 && a[3]<t+0.3*(t-b)
                }).min_by(|a,b|b.0[1].total_cmp(&a.0[1]));
                if let Some((a,l))=nose{
                    let dark=length(l)>1.5*PI*((a[2]-a[0])+(a[3]-a[1]))*0.5
                        || side.lines.iter().any(|l|bbox(l)==tip && length(l)>1.5*PI*((tip[2]-tip[0])+(tip[3]-tip[1]))*0.5);
                    let f=deepest+(tip[0]-deepest).min(-0.04)*strength;
                    let e=deepest+0.12;
                    let (cx,cy)=((a[0]+a[2])*0.5,(a[1]+a[3])*0.5);
                    let (rx,ry)=(((a[2]-a[0])*0.5).max(0.05),((a[3]-a[1]+(tip[3]-tip[1])*strength)*0.25*(2.-strength)).max(0.05));
                    nose_line=o.ink.iter().position(|k|std::ptr::eq(k,l));
                    let slices:Vec<[f32;5]>=(1..12).map(|k|{
                        let u=PI*k as f32/12.;let w=u.sin();
                        [cy+ry*u.cos(),cx-rx*w,cx+rx*w,(f+e)*0.5-(e-f)*0.5*w,(f+e)*0.5+(e-f)*0.5*w]
                    }).collect();
                    let mesh=loft(&slices,1.);
                    let label=parts.len() as u16+1;
                    parts.push(Part{piece:crate::paint::LINE+nose_line.unwrap_or(0) as u32,verts:mesh.0,tris:mesh.1,mask:Mask::bit(3),label,dark,bone:None,creases:vec![],axis:vec![]});
                }
            }
        }
    }

    // Lay the remaining ink on the front of the volumes.
    let mut paper=Raster::new([-4.2-o.ink.iter().flatten().map(|p|p[0].abs()).fold(0.,f32::max)*0.05;2],
        o.ink.iter().flatten().map(|p|p[0].abs().max(p[1].abs())).fold(4.2,f32::max)*2.1,600);
    for (k,p) in parts.iter().enumerate(){for t in &p.tris{paper.tri(t.map(|i|p.verts[i as usize]),k as u32+1);}}
    let volume_lines:Vec<usize>=volumes.iter().copied().chain(muzzle).map(|i|shapes[i].line).collect();
    let mut details=vec![];
    for (i,l) in o.ink.iter().enumerate(){
        if volume_lines.contains(&i)||nose_line==Some(i)||l.len()<2{continue}
        let mut pts=vec![];
        for w in l.windows(2){
            let n=((dist(w[0],w[1])/0.04).ceil() as usize).max(1);
            for j in 0..n{pts.push(mix2(w[0],w[1],j as f32/n as f32));}
        }
        pts.push(l[l.len()-1]);
        details.push(pts.into_iter().map(|p|{
            let (z,id)=paper.look(p);
            ([p[0],p[1],if id>0{z}else{0.}],(id>0).then(||id as usize-1))
        }).collect());
    }
    // Joints sit in the middle of the limb, wherever the side view puts it.
    for (g,list) in GROUPS.iter().enumerate().filter(|_|!free){
        let Some(root)=order.iter().copied().find(|&i|group[i]==Some(g)) else{continue};
        let axis=&parts[made[root].unwrap()].axis;
        for &b in *list{
            let p=[pivots[b][0],pivots[b][1]];
            pivots[b][2]=axis.iter().min_by(|a,b|dist([a[0],a[1]],p).total_cmp(&dist([b[0],b[1]],p))).map_or(0.,|q|q[2]);
        }
    }
    let mut s=Solid{parts,details,pivots,ends:None,unit:1.,jump:0.27,tips:vec![],extra:vec![],arms:false,base:0,seats:vec![],fold:false};
    if free{free_joints(o,&mut s);}
    Some(s)
}

/// Depth buffer that also remembers which volume is in front.
pub(crate) struct Raster{n:usize,pub(crate) lo:P2,pub(crate) scale:f32,depth:Vec<f32>,pub(crate) id:Vec<u32>}
impl Raster{
    pub(crate) fn new(lo:P2,extent:f32,n:usize)->Self{
        Self{n,lo,scale:(n-1) as f32/extent,depth:vec![f32::INFINITY;n*n],id:vec![0;n*n]}
    }
    pub(crate) fn tri(&mut self,t:[V3;3],id:u32){
        let [a,b,c]=t.map(|p|[(p[0]-self.lo[0])*self.scale,(p[1]-self.lo[1])*self.scale,p[2]]);
        let (u,v)=(sub(b,a),sub(c,a));
        let det=u[0]*v[1]-u[1]*v[0];
        if det.abs()<1e-6{return}
        let top=self.n as f32-1.;
        let range=|k:usize|{
            let lo=a[k].min(b[k]).min(c[k]).ceil().clamp(0.,top);
            let hi=a[k].max(b[k]).max(c[k]).floor().clamp(-1.,top);
            (lo as i32,hi as i32)
        };
        let (y0,y1)=range(1);let (x0,x1)=range(0);
        for y in y0..=y1{for x in x0..=x1{
            let (dx,dy)=(x as f32-a[0],y as f32-a[1]);
            let s=(dx*v[1]-dy*v[0])/det;let t=(dy*u[0]-dx*u[1])/det;
            if s< -0.0005||t< -0.0005||s+t>1.0005{continue}
            let i=y as usize*self.n+x as usize;
            let z=a[2]+s*u[2]+t*v[2];
            if z<self.depth[i]{self.depth[i]=z;self.id[i]=id;}
        }}
    }
    pub(crate) fn look(&self,p:P2)->(f32,u32){
        let [x,y]=[0,1].map(|k|((p[k]-self.lo[k])*self.scale).round().clamp(0.,self.n as f32-1.) as usize);
        (self.depth[y*self.n+x],self.id[y*self.n+x])
    }
}

impl Solid{
    fn world(&self,o:&Object3D,cam:&Camera)->Vec<Aff>{
        let mut out:Vec<Aff>=vec![];
        let t=o.template();
        if self.ends.is_some(){
            let Some(t)=t else{return vec![o.global(cam);self.pivots.len()]};
            for (i,b) in t.bones.iter().enumerate(){
                let base=b.parent.and_then(|j|out.get(j).copied()).unwrap_or_else(||o.global(cam));
                if b.parent.is_none(){out.push(base);continue}
                let mut r=euler(o.joint(i));
                if t.jaw==Some(i){r=mm(&r,&rot_z(-o.face.mouth_open.clamp(0.,1.)*0.55));}
                let p=self.pivots[i];
                out.push(base.then(&Aff{m:r,t:sub(p,mv(&r,p))}));
            }
            return out
        }
        for i in 0..self.pivots.len().min(if o.anatomy.free(){1}else{16}){
            let p=self.pivots[i];
            let r=euler(o.joint(i));
            let parent=if i==0{None}else if o.anatomy.active(){Some(crate::anatomy::PARENT[i])}
                else{t.and_then(|t|t.bones[i].parent)};
            let base=parent.map_or_else(||o.global(cam),|j|out[j]);
            out.push(if i==0&&o.anatomy.active(){base}else{base.then(&Aff{m:r,t:sub(p,mv(&r,p))})});
        }
        if !self.extra.is_empty(){out.resize(self.pivots.len().max(pieces::BONES),Aff::id());}
        for &(i,parent) in &self.extra{
            let (p,r)=(self.pivots[i],euler(o.joint(i)));
            out[i]=out[parent].then(&Aff{m:r,t:sub(p,mv(&r,p))});
        }
        out
    }
    /// Every joint and bone end in the current pose.
    pub fn posed(&self,o:&Object3D,cam:&Camera)->Option<(Vec<V3>,Vec<V3>)>{
        let ends=self.ends.as_ref()?;
        let w=self.world(o,cam);
        let go=|v:&Vec<V3>|v.iter().zip(&w).map(|(p,w)|w.apply(*p)).collect::<Vec<_>>();
        Some((go(&self.pivots),go(ends)))
    }
    /// How what carries the bone of a part drawn apart is turned.
    pub fn carrier(&self,o:&Object3D,cam:&Camera,i:usize)->Option<M3>{
        let parent=self.extra.iter().find(|e|e.0==i)?.1;
        Some(self.world(o,cam)[parent].m)
    }
    /// Pivot and end of a bone on the sheet, inside the limb it moves.
    pub fn bone(&self,o:&Object3D,cam:&Camera,i:usize)->Option<(V3,V3)>{
        if let Some(ends)=&self.ends{
            let w=*self.world(o,cam).get(i)?;
            return Some((w.apply(self.pivots[i]),w.apply(ends[i])))
        }
        if i>=self.pivots.len(){return None}
        if i==0&&o.anatomy.free(){return None}
        if i>=pieces::FIRST||!self.tips.is_empty()&&i>=self.base{
            if !self.extra.iter().any(|e|e.0==i){return None}
            let w=self.world(o,cam)[i];
            return Some((w.apply(self.pivots[i]),w.apply(self.tips[i])))
        }
        let mut end=*bones(o)?.1.get(i)?;
        let group=GROUPS.iter().find(|g|g.contains(&i))?;
        end[2]=self.pivots[if group.contains(&(i+1)){i+1}else{i}][2];
        if self.arms&&pieces::WINGS.contains(&i){end=self.tips[i];}
        let w=self.world(o,cam)[i];
        Some((w.apply(self.pivots[i]),w.apply(end)))
    }
    /// Where a point carried by some bones goes on the sheet (with its depth).
    fn placer<'a>(&'a self,o:&'a Object3D,cam:&'a Camera)->Option<impl Fn(Mask,Option<usize>,V3)->V3+'a>{
        let world=self.world(o,cam);
        let linked=self.ends.is_some();
        let (flat,ends)=if linked{(vec![],vec![])}else{bones(o)?};
        let rig=(!linked).then(||Rig::new(o,cam));
        Some(move |mask:Mask,bone:Option<usize>,p:V3|->V3{
            let q=if linked{world[bone.unwrap_or(0)].apply(p)}
            else if let (ALL,Some(rig))=(mask,&rig){rig.skin(p[0],p[1]).apply(p)}
            else if let Some(j)=mask.only(){world[j].apply(p)}
            else{
                let (mut sum,mut q)=(0.,[0.;3]);
                let wings=self.arms&&mask.joints().all(|j|pieces::WINGS.contains(&j));
                for b in mask.joints(){
                    let d=if o.anatomy.free()||wings||b>=pieces::FIRST{seg_dist3(p,self.pivots[b],self.tips[b])}else{seg_dist([p[0],p[1]],flat[b],ends[b])};
                    let w=1./(d*d+0.02).powi(3);
                    q=add(q,mul(world[b].apply(p),w));sum+=w;
                }
                mul(q,1./sum)
            };
            let s=cam.near(q);
            [s[0],s[1],q[2]]
        })
    }
    /// All the vertices, volume after volume, in the current pose.
    pub fn pose(&self,o:&Object3D,cam:&Camera)->Option<Vec<V3>>{
        let place=self.placer(o,cam)?;
        Some(self.parts.iter().flat_map(|p|p.verts.iter().map(|v|place(p.mask,p.bone,*v)).collect::<Vec<_>>()).collect())
    }
    pub fn render(&self,o:&Object3D,cam:&Camera,wire:bool)->Vec<Stroke>{
        let linked=self.ends.is_some();
        let Some(place)=self.placer(o,cam) else{return vec![]};
        let placed:Vec<Vec<V3>>=self.parts.iter().map(|p|p.verts.iter().map(|v|place(p.mask,p.bone,*v)).collect()).collect();
        let b=placed.iter().flatten().fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],|b,p|[b[0].min(p[0]),b[1].min(p[1]),b[2].max(p[0]),b[3].max(p[1])]);
        let extent=(b[2]-b[0]).max(b[3]-b[1]).max(1.)*1.03;
        const N:usize=800;
        let mut r=Raster::new([(b[0]+b[2]-extent)*0.5,(b[1]+b[3]-extent)*0.5],extent,N);
        for (k,p) in self.parts.iter().enumerate(){
            for t in &p.tris{r.tri(t.map(|i|placed[k][i as usize]),k as u32+1);}
        }
        let unit=o.size*o.stretch[0].max(o.stretch[1])*self.unit;
        let mut out=vec![];
        if wire{
            for (k,p) in self.parts.iter().enumerate(){
                for t in p.tris.iter().step_by(2){
                    for (a,b) in [(0,1),(1,2)]{
                        let (a,b)=(placed[k][t[a] as usize],placed[k][t[b] as usize]);
                        if [a,b].iter().all(|p|p[2]<=r.look([p[0],p[1]]).0+unit*0.03){
                            out.push(Stroke{pts:vec![[a[0],a[1]],[b[0],b[1]]],color:[112,159,186,255],width:0.65});
                        }
                    }
                }
            }
        }
        for line in &self.details{
            let pts:Vec<_>=line.iter().map(|(p,k)|{
                let q=place(k.map_or(ALL,|k|self.parts[k].mask),k.and_then(|k|self.parts[k].bone),*p);
                let (z,id)=r.look([q[0],q[1]]);
                // Lines on a thin part show on the face that is turned this way.
                let seen=k.is_none_or(|k|{
                    let part=&self.parts[k];
                    if part.piece<pieces::PART{return true}
                    let face=sub(part.axis[1],part.axis[0]);
                    let up=dot(sub(*p,part.axis[0]),face);
                    if up.abs()<1e-4{return false}
                    let n=sub(place(part.mask,None,add(*p,mul(face,0.1*up.signum()))),q);
                    n[2]< -0.2*len(n)
                });
                ([q[0],q[1]],seen&&(q[2]<=z+unit*0.045 || k.is_none()&&id==0))
            }).collect();
            push_runs(&mut out,&pts,false,o.color,o.width);
        }
        for p in &self.parts{for line in &p.creases{
            let pts:Vec<_>=line.iter().map(|v|{
                let q=place(p.mask,p.bone,*v);
                ([q[0],q[1]],q[2]<=r.look([q[0],q[1]]).0+unit*0.03)
            }).collect();
            push_runs(&mut out,&pts,false,o.color,o.width*0.95);
        }}
        let mut labels:Vec<u16>=r.id.iter().map(|&i|if i==0{0}else{self.parts[i as usize-1].label}).collect();
        for (k,_) in self.parts.iter().enumerate().filter(|(_,p)|p.dark){
            let step=(o.width*0.6*r.scale).max(1.);
            let mut y=0.;
            while (y as usize)<N{
                let row=y as usize*N;
                let mut from=None;
                for x in 0..N{
                    let hit=r.id[row+x]==k as u32+1;
                    if hit&&from.is_none(){from=Some(x);}
                    if let (false,Some(a))=(hit,from){
                        let p=|x:usize|[r.lo[0]+x as f32/r.scale,r.lo[1]+(y as usize) as f32/r.scale];
                        out.push(Stroke{pts:vec![p(a),p(x)],color:o.color,width:o.width});
                        from=None;
                    }
                }
                y+=step;
            }
        }
        soften(&mut labels,N);
        clean(&mut labels,N,60);
        trace(&mut out,&labels,&r,self.jump*unit,linked,o);
        out
    }
}

/// Removes slivers one or two pixels wide, left where two limbs almost line up.
fn soften(labels:&mut Vec<u16>,n:usize){
    for _ in 0..4{
        let old=labels.clone();
        for y in 2..n-2{for x in 2..n-2{
            let i=y*n+x;
            let l=old[i];
            if old[i-1]==l&&old[i+1]==l&&old[i-n]==l&&old[i+n]==l{continue}
            let mut count=[(0u16,0u8);25];
            let mut used=0;
            for v in y-2..=y+2{for u in x-2..=x+2{
                let k=old[v*n+u];
                match count[..used].iter_mut().find(|c|c.0==k){
                    Some(c)=>c.1+=1,
                    None=>{count[used]=(k,1);used+=1;}
                }
            }}
            let own=count[..used].iter().find(|c|c.0==l).map_or(0,|c|c.1);
            if let Some(best)=count[..used].iter().max_by_key(|c|c.1){if own<12&&best.1>own{labels[i]=best.0;}}
        }}
    }
}

/// Merges specks of a few pixels (volumes that just graze each other) with what surrounds them.
fn clean(labels:&mut [u16],n:usize,small:usize){
    let mut seen=vec![false;n*n];
    for start in 0..n*n{
        if seen[start]{continue}
        let l=labels[start];
        let mut region=vec![start];
        seen[start]=true;
        let mut k=0;
        let mut around=l;
        while k<region.len(){
            let i=region[k];k+=1;
            let (x,y)=(i%n,i/n);
            for (ok,j) in [(x>0,i.wrapping_sub(1)),(x+1<n,i+1),(y>0,i.wrapping_sub(n)),(y+1<n,i+n)]{
                if !ok{continue}
                if labels[j]!=l{around=labels[j];}
                else if !seen[j]{seen[j]=true;region.push(j);}
            }
        }
        if region.len()<small{for i in region{labels[i]=around;}}
    }
}

/// Lines between volumes, around the figure and where a limb passes in front of itself.
fn trace(out:&mut Vec<Stroke>,labels:&[u16],r:&Raster,jump:f32,convex:bool,o:&Object3D){
    let n=r.n;
    let w=n+1;
    // Links of each pixel corner: right, down, left, up.
    let mut links=vec![0u8;w*w];
    let edge=|i:usize,j:usize|labels[i]!=labels[j] ||
        labels[i]!=0 && !(convex&&r.id[i]==r.id[j]) && r.depth[i].is_finite() && r.depth[j].is_finite() && (r.depth[i]-r.depth[j]).abs()>jump;
    for y in 0..n{for x in 0..n{
        let i=y*n+x;
        if x+1<n && edge(i,i+1){links[y*w+x+1]|=2;links[(y+1)*w+x+1]|=8;}
        if y+1<n && edge(i,i+n){links[(y+1)*w+x]|=1;links[(y+1)*w+x+1]|=4;}
    }}
    let step=[1isize,w as isize,-1,-(w as isize)];
    let starts:Vec<usize>=(0..w*w).filter(|&i|links[i]!=0 && links[i].count_ones()!=2)
        .chain((0..w*w).filter(|&i|links[i].count_ones()==2)).collect();
    let degree:Vec<u32>=links.iter().map(|l|l.count_ones()).collect();
    for s in starts{
        while links[s]!=0{
            let mut path=vec![s];
            let mut i=s;
            loop{
                let k=links[i].trailing_zeros() as usize;
                if k>7{break}
                let j=(i as isize+step[k]) as usize;
                links[i]&=!(1<<k);links[j]&=!(1<<((k+2)%4));
                path.push(j);i=j;
                if degree[i]!=2||i==s{break}
            }
            let closed=path.len()>3&&path[0]==path[path.len()-1];
            let loose=degree[path[0]]==1||degree[i]==1;
            if path.len()<if closed{24}else if loose{if convex{48}else{30}}else{3}{continue}
            let mut pts:Vec<P2>=path.iter().map(|&i|[(i%w) as f32-0.5,(i/w) as f32-0.5]).collect();
            if closed{pts.pop();}
            let m=pts.len();
            for _ in 0..14{
                let old=pts.clone();
                for k in 0..m{
                    if !closed&&(k==0||k+1==m){continue}
                    let (a,b)=(old[(k+m-1)%m],old[(k+1)%m]);
                    pts[k]=[0,1].map(|c|old[k][c]*0.4+(a[c]+b[c])*0.3);
                }
            }
            let mut line:Vec<P2>=pts.iter().step_by(3).copied().collect();
            if closed{line.push(line[0]);}else if (m-1)%3!=0{line.push(pts[m-1]);}
            out.push(Stroke{pts:line.iter().map(|p|[r.lo[0]+p[0]/r.scale,r.lo[1]+p[1]/r.scale]).collect(),color:o.color,width:o.width*0.95});
        }
    }
}

/// The character of the person's report, redrawn by hand: wobbly lines, loops that
/// miss or overshoot, scribbled eyes, and a muzzle left open on the side view.
#[cfg(test)]
fn freehand()->[Lines;2]{
    use crate::anatomy::tube;
    let wobble=|l:Vec<P2>,seed:f32|->Vec<P2>{
        let l=resample(&l,90);
        l.iter().enumerate().map(|(i,p)|{let a=i as f32;
            [p[0]+1.3*(a*0.41+seed).sin()+0.7*(a*1.3+seed*2.).sin(),p[1]+1.3*(a*0.37+seed*1.7).cos()+0.6*(a*1.1).sin()]}).collect()
    };
    let arc=|x:f32,y:f32,w:f32,h:f32,from:f32,to:f32|->Vec<P2>{
        (0..=60).map(|i|{let a=(from+(to-from)*i as f32/60.)*TAU;[x+w*a.cos(),y+h*a.sin()]}).collect()
    };
    let dot=|x:f32,y:f32,w:f32|->Vec<P2>{(0..60).map(|i|{let a=i as f32*1.9;let r=w*(i%7) as f32/6.;[x+r*a.cos(),y+0.6*r*a.sin()]}).collect()};
    let mut face=vec![
        wobble(arc(250.,128.,86.,85.,-0.2,0.77),1.),wobble(arc(140.,47.,54.,43.,0.1,1.07),2.),wobble(arc(355.,46.,54.,38.,0.55,1.5),3.),
        wobble(arc(252.,176.,73.,36.,0.,0.98),4.),dot(203.,123.,6.),dot(296.,123.,6.),dot(252.,167.,12.),
        vec![[212.,180.],[230.,188.],[260.,190.],[284.,188.]],
        wobble(vec![[190.,210.],[300.,208.],[335.,235.],[342.,330.],[350.,410.],[330.,450.],[260.,472.],[190.,455.],[157.,410.],[155.,300.],[158.,240.],[178.,212.]],5.)];
    for s in [-1.,1.]{
        let p=|x:f32,y:f32|[250.+x*s,y];
        face.push(tube(&[p(80.,232.),p(110.,320.),p(155.,470.)],15.));
        face.push(tube(&[p(45.,436.),p(66.,560.),p(68.,700.)],15.));
        face.push(wobble(arc(250.+s*90.,718.,48.,34.,0.2,1.18),6.+s));
        for (x,y) in [(240.,440.),(222.,495.),(198.,560.),(105.,530.)]{face.push(tube(&[p(155.,480.),p(x,y)],13.));}
    }
    let mut side=vec![
        wobble(arc(250.,128.,86.,85.,0.02,-0.76),1.),wobble(arc(241.,45.,14.,40.,0.75,1.72),2.),
        wobble(vec![[338.,139.],[380.,142.],[408.,160.],[417.,182.],[405.,205.],[370.,214.],[330.,214.],[290.,208.],[243.,213.]],3.),
        dot(434.,180.,17.),dot(296.,122.,6.),vec![[365.,198.],[387.,206.]],
        wobble(vec![[258.,214.],[205.,214.],[180.,260.],[172.,330.],[175.,430.],[205.,465.],[290.,477.],[325.,455.],[340.,410.],[325.,335.],[290.,260.],[267.,218.]],5.),
        tube(&[[232.,228.],[232.,310.],[250.,370.],[290.,397.],[385.,420.]],15.),
        tube(&[[237.,434.],[249.,560.],[249.,733.]],14.),wobble(arc(300.,723.,64.,33.,0.8,1.78),7.)];
    for (x,y) in [(430.,373.),(446.,413.),(440.,450.),(405.,490.)]{side.push(tube(&[[388.,424.],[x,y]],13.));}
    [face,side]
}

#[test]
fn freehand_character_keeps_its_parts_when_turned(){
    let [face,side]=freehand();
    let cam=Camera::default();
    let mut sheet=image::RgbaImage::new(1750,1620);
    for row in 0..3{
        let mut o=crate::sketch::fit(&face).unwrap();
        if row!=1{o.profile=side.clone();}
        let solid=build(&o).expect("separate volumes");
        // body, head, 2 ears, 2 arms, 2 legs, 2 feet, 8 fingers, muzzle (and the nose with a side view)
        assert_eq!(solid.parts.len(),19+(row!=1) as usize);
        for (i,yaw) in [0.,0.7,1.5708,-0.7,PI].into_iter().enumerate(){
            o.rot=[yaw,if row==2{0.25}else{0.},0.];o.size=62.;o.width=2.;
            if row==2{o.set_joint(4,[0.,0.,0.9]);o.set_joint(5,[0.,0.,0.6]);o.set_joint(3,[0.4,0.,0.]);o.set_joint(10,[0.,-0.6,0.]);}
            let lines=crate::ink::render(&o,&cam);
            assert!(!lines.is_empty());
            assert_eq!(o.joint_handles(&cam).len(),15);
            let d=crate::model::Drawing{strokes:vec![],objects:vec![o.clone()]};
            let tile=crate::export::render_image(&d,&cam,960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,305,0,350,540).to_image(),i as i64*350,row*540);
        }
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/freehand.png").unwrap();
    // A forearm drawn forwards on the side view carries its handle with it.
    let mut o=crate::sketch::fit(&face).unwrap();
    o.rot=[1.5708,0.,0.];o.size=62.;
    let flat=o.joint_handles(&cam)[5].1;
    o.profile=side.clone();
    let hand=o.joint_handles(&cam)[5].1;
    assert!((hand[0]-flat[0]).abs()>40.,"{flat:?} {hand:?}");
    let start=std::time::Instant::now();
    for i in 0..20{o.rot[0]=0.1+i as f32*0.05;crate::ink::render(&o,&cam);}
    println!("turning: {:?} per picture",start.elapsed()/20);
}

/// Other ways of drawing the same figure: head and muzzle in a single line on the
/// side view, a side view made of one outline, a posed arm, and the mesh view.
#[test]
fn freehand_variants(){
    let [face,side]=freehand();
    let cam=Camera::default();
    let mut sheet=image::RgbaImage::new(1750,1080);
    let mut one=side.clone();
    let muzzle=one.remove(2);
    one[0].reverse();
    one[0].extend(muzzle);
    let outline=vec![vec![[170.,60.],[250.,20.],[330.,80.],[340.,140.],[430.,175.],[400.,212.],[290.,214.],[340.,410.],[300.,470.],
        [265.,480.],[265.,690.],[364.,720.],[350.,753.],[236.,753.],[235.,480.],[175.,430.],[180.,260.],[220.,212.],[170.,150.],[170.,60.]]];
    for (row,profile) in [one,outline].into_iter().enumerate(){
        let mut o=crate::sketch::fit(&face).unwrap();
        o.profile=profile;o.size=62.;o.width=2.;
        let solid=build(&o).unwrap();
        assert!(solid.parts.len()>=19);
        let front=solid.parts.iter().filter(|p|p.mask==Mask::bit(3)).flat_map(|p|&p.verts).map(|v|v[2]).fold(0.,f32::min);
        assert!(front< -1.5,"the muzzle follows the side view: {front}");
        for i in 0..5{
            o.rot=[[0.7,1.5708,-0.5,2.4,0.7][i],[0.,0.,0.5,0.,0.][i],0.];
            if i==2{o.set_joint(7,[0.,0.,-1.2]);o.set_joint(11,[0.,0.7,0.]);}
            let strokes=crate::ink::render_view(&o,&cam,i==4);
            let d=crate::model::Drawing{strokes,objects:vec![]};
            let tile=crate::export::render_image(&d,&cam,960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,305,0,350,540).to_image(),i as i64*350,row as i64*540);
        }
        // Closed volumes, facing outwards, for the saved model.
        let (v,t)=crate::ink::reference_mesh(&o);
        assert!(t.iter().all(|&i|(i as usize)<v.len()) && v.iter().flatten().all(|x|x.is_finite()));
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/freehand-variants.png").unwrap();
}
