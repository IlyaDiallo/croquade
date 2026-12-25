//! Models drawn from the side. The profile is the main drawing and the two flanks are the
//! same: what is in the middle (body, head, tail) is as thick on both sides, what is on a
//! flank (leg, ear, wing, eye) is found again on the other one. A front view, when there is
//! one, gives the widths.
use super::*;
use crate::anatomy::TAILS;
use serde::{Deserialize,Serialize};

/// The joints of the tail together.
const TAIL:Mask=Mask::low(7<<TAILS[0]);
/// The back and the neck, the head, or all of them.
const BACK:Mask=Mask::low(7);
const SKULL:Mask=Mask::low(8);
const SPINE:Mask=Mask::low(15);

/// Where a shape of the profile goes.
pub const AUTO:u8=0;
pub const MIDDLE:u8=1;
pub const BOTH:u8=2;
pub const DETAIL:u8=3;
/// The wing at rest: shown on each flank when the open wings are not.
pub const FOLD:u8=4;

#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq)]
pub struct FromSide{
    /// One choice per line of the profile (missing: automatic).
    #[serde(default)]
    pub places:Vec<u8>,
    /// Parts drawn apart (open wings).
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub pieces:Vec<pieces::Piece>,
}
impl FromSide{
    pub fn place(&self,line:usize)->u8{self.places.get(line).copied().unwrap_or(AUTO)}
    pub fn set(&mut self,line:usize,place:u8){
        if self.places.len()<=line{self.places.resize(line+1,AUTO);}
        self.places[line]=place;
    }
    pub fn drop_line(&mut self,line:usize){if line<self.places.len(){self.places.remove(line);}}
}

#[derive(Clone,Copy,PartialEq,Debug)]
enum Side3{Middle,Both,Near,Far}
struct Plan{
    /// The drawing, with the strokes of a same outline put together.
    ink:Lines,
    shapes:Vec<Shape>,
    /// Shapes that are volumes, from the body outwards, with what each one hangs from.
    order:Vec<usize>,
    parent:Vec<usize>,
    side:Vec<Side3>,
    /// Limb (index in GROUPS) of each shape of the flanks; none on the head or the body.
    limb:Vec<Option<usize>>,
    fold:Vec<bool>,
    /// The one on the other flank, when both were drawn.
    twin:Vec<Option<usize>>,
}

fn half_height(s:&Shape)->f32{(s.b[3]-s.b[1])*0.5}
/// Where a shape begins: the end of a limb, or the part of its outline inside what carries it.
fn root(s:&Shape,on:&Shape)->P2{
    let near=|p:P2|on.poly.iter().map(|q|dist(p,*q)).fold(f32::MAX,f32::min)*if contains(&on.poly,p){-1.}else{1.};
    if let Some((a,_))=&s.axis{return if near(a[0])<near(a[32]){a[0]}else{a[32]}}
    let inside:Vec<P2>=s.poly.iter().copied().filter(|p|contains(&on.poly,*p)).collect();
    if inside.is_empty(){return *s.poly.iter().min_by(|a,b|near(**a).total_cmp(&near(**b))).unwrap()}
    let n=inside.len() as f32;
    [inside.iter().map(|p|p[0]).sum::<f32>()/n,inside.iter().map(|p|p[1]).sum::<f32>()/n]
}

/// Legs of an animal drawn in one line, body and legs together: the body without them, then
/// each leg with a round top that goes into the body.
fn legs(o:&Object3D,s:&Shape)->Option<(Shape,Vec<Shape>)>{
    let n=s.poly.len();
    let height=s.b[3]-s.b[1];
    let at=|k:usize|s.poly[k%n];
    // The leg stops at its hip.
    let free=o.anatomy.free();
    let hips:Vec<P2>=if free{o.anatomy.limbs().iter().map(|l|o.anatomy.ends(l[0])[0]).collect()}else{vec![]};
    let top=|x:f32|if let (true,Some(h))=(free,hips.iter().min_by(|a,b|(a[0]-x).abs().total_cmp(&(b[0]-x).abs()))){
        h[1].clamp(s.b[1]+height*0.3,s.b[1]+height*0.65)
    }else if o.anatomy.active()&&!free{
        let hips:&[usize]=if o.anatomy.kind==2{&[4,10]}else{&[10]};
        let h=hips.iter().map(|&h|o.anatomy.points[h]).min_by(|a,b|(a[0]-x).abs().total_cmp(&(b[0]-x).abs())).unwrap();
        h[1].clamp(s.b[1]+height*0.3,s.b[1]+height*0.65)
    }else{s.b[1]+height*0.6};
    let mut found:Vec<(usize,usize,f32)>=vec![];
    for foot in 0..n{
        let y=at(foot)[1];
        if y>s.b[1]+0.2*height||y>at(foot+n-1)[1]||y>=at(foot+1)[1]{continue}
        // How far each side of the leg rises, without coming down into another leg.
        let climb=|step:usize|{
            let mut most=y;
            (1..n/2).take_while(|&k|{let v=at(foot+n*8+k*step)[1];most=most.max(v);v>most-0.05*height}).last().unwrap_or(0)
        };
        let (after,before)=(climb(1),climb(n-1));
        let mut best:Option<(usize,usize,f32)>=None;
        for i in 2..=before{for j in 2..=after{
            let (a,b)=(at(foot+n-i),at(foot+j));
            let (high,low)=(a[1].max(b[1]),a[1].min(b[1]));
            let rise=low-y;
            if rise<0.17*height||high>top((a[0]+b[0])*0.5)||best.is_some_and(|b|b.2>=rise){continue}
            let ring:Vec<P2>=(foot+n-i..=foot+n+j).map(at).collect();
            let area=(0..ring.len()).map(|k|{let (p,q)=(ring[k],ring[(k+1)%ring.len()]);p[0]*q[1]-p[1]*q[0]}).sum::<f32>().abs()*0.5;
            let wide=dist(a,b);
            if wide>1.55*area/rise||wide>rise*1.1||high-low>wide*0.8||![0.25,0.5,0.75].iter().all(|f|contains(&s.poly,mix2(a,b,*f))){continue}
            // Room for the hip under the back.
            let m=mix2(a,b,0.5);
            if !contains(&s.poly,[m[0],m[1]+0.65*wide]){continue}
            best=Some((foot+n-i,foot+n+j,rise));
        }}
        found.extend(best);
    }
    // A foot has a heel and toes: keep the longest leg of each place.
    found.sort_by(|a,b|b.2.total_cmp(&a.2));
    let mut kept:Vec<(usize,usize)>=vec![];
    for (a,b,_) in found{
        // Two legs side by side may begin at the same point.
        let mine=|k:usize|(a+1..b).any(|q|q%n==k%n);
        if !kept.iter().any(|&(c,d)|(c+1..d).any(mine)){kept.push((a,b));}
    }
    if kept.is_empty()||kept.len()>if free{8}else{4}{return None}
    let mut list=vec![];
    for &(a,b) in &kept{
        let mut ring:Vec<P2>=(a..=b).map(at).collect();
        let (p,q)=(at(b),at(a));
        let (mid,r)=(mix2(p,q,0.5),dist(p,q)*0.5);
        let c=ring.iter().fold([0.;2],|c,v|[c[0]+v[0]/ring.len() as f32,c[1]+v[1]/ring.len() as f32]);
        let u=[(p[0]-mid[0])/r,(p[1]-mid[1])/r];
        let mut v=[-u[1],u[0]];
        if v[0]*(mid[0]-c[0])+v[1]*(mid[1]-c[1])<0.{v=[-v[0],-v[1]];}
        // The hip stays under the back.
        let room=(4..=10).rev().map(|k|k as f32*0.1).find(|f|[-0.6,0.,0.6].iter().all(|q:&f32|{
            let up=1.45*f*(1.-q*q).sqrt();
            contains(&s.poly,[0,1].map(|k|mid[k]+r*(u[k]*q+v[k]*up)))
        })).unwrap_or(0.4);
        for k in 0..=12{
            let t=std::f32::consts::PI*k as f32/12.;
            ring.push([0,1].map(|k|mid[k]+r*(u[k]*t.cos()+v[k]*room*(t.sin()*1.15+0.25*t.sin().min(0.4)/0.4))));
        }
        let mut leg=Shape::new(s.line,&ring,0.24)?;
        leg.cut=true;
        list.push(leg);
    }
    let gone=|k:usize|kept.iter().any(|&(a,b)|(a+1..b).any(|q|q%n==k));
    let mut rest:Vec<P2>=(0..n).filter(|&k|!gone(k)).map(at).collect();
    rest.push(rest[0]);
    let body=Shape::new(s.line,&rest,0.24)?;
    // One leg alone could be anything that sticks out; several may well be thicker than the body.
    let most=if list.len()>1{1.8}else{0.6};
    list.iter().all(|l|l.area<most*body.area).then_some((body,list))
}

/// How much of a shape is along the tail of the skeleton rather than along its other bones.
fn on_tail(o:&Object3D,s:&Shape)->f32{
    let (Some(t),Some((a,z)))=(o.anatomy.tail(),bones(o)) else{return 0.};
    let at=|p:P2|[p[0],p[1],0.];
    let mine=s.poly.iter().map(|p|mix2(*p,s.c,if s.axis.is_some(){0.}else{0.3})).filter(|p|{
        let tail=(0..3).map(|k|seg_dist(*p,at(t[k]),at(t[k+1]))).fold(f32::MAX,f32::min);
        (0..16).all(|i|seg_dist(*p,a[i],z[i])>tail)
    }).count();
    mine as f32/s.poly.len() as f32
}
/// The tail of a four-legged animal drawn as a tube behind its body: four points along it.
pub fn tail(o:&Object3D)->Option<[P2;4]>{
    let p=plan(o)?;
    let body=p.order[0];
    let b=p.shapes[body].b;
    p.order.iter().skip(1).filter(|&&i|p.side[i]==Side3::Middle&&p.parent[i]==body).filter_map(|&i|{
        let s=&p.shapes[i];
        let mut axis=s.axis.as_ref()?.0.clone();
        let from=root(s,&p.shapes[body]);
        if dist(axis[32],from)<dist(axis[0],from){axis.reverse();}
        // It begins at the back and goes further back, or up.
        ((from[0]-b[0])/(b[2]-b[0])<0.3&&(axis[32][0]<from[0]+0.1*(b[2]-b[0]))).then_some((s.area,[0,11,22,32].map(|k|[axis[k][0],axis[k][1]])))
    }).max_by(|a,b|a.0.total_cmp(&b.0)).map(|v|v.1)
}

/// The profile with its outlines in one piece, and what was chosen for each.
fn whole(o:&Object3D)->(Lines,FromSide){
    let mut choice=o.side.clone().unwrap_or_default();
    let (ink,lead)=weld(&o.ink,|i|choice.place(i)==DETAIL);
    for (i,&k) in lead.iter().enumerate(){
        if k!=i&&choice.place(k)==AUTO&&choice.place(i)!=AUTO{choice.set(k,choice.place(i));}
    }
    (ink,choice)
}
pub fn ink(o:&Object3D)->Lines{whole(o).0}
/// The strokes that make the same outline as this one, itself included.
pub fn mates(ink:&Lines,side:&FromSide,line:usize)->Vec<usize>{
    let lead=weld(ink,|i|side.place(i)==DETAIL).1;
    (0..lead.len()).filter(|&i|lead[i]==lead[line]).collect()
}

fn plan(o:&Object3D)->Option<Plan>{
    let (ink,choice)=whole(o);
    let mut shapes:Vec<Shape>=ink.iter().enumerate().filter_map(|(i,l)|Shape::new(i,l,0.24))
        .filter(|s|s.area>0.04||matches!(choice.place(s.line),MIDDLE|BOTH|FOLD)).collect();
    shapes.sort_by(|a,b|b.area.total_cmp(&a.area));
    if let Some(i)=shapes.iter().position(|s|choice.place(s.line)!=DETAIL).filter(|&i|choice.place(shapes[i].line)==AUTO){
        if let Some((body,mut list))=legs(o,&shapes[i]){
            // The legs after the rest: they may be larger than the body that carries them.
            shapes[i]=body;shapes.sort_by(|a,b|b.area.total_cmp(&a.area));
            list.sort_by(|a,b|b.area.total_cmp(&a.area));shapes.append(&mut list);
        }
    }
    let n=shapes.len();
    let body=(0..n).find(|&i|!shapes[i].cut&&choice.place(shapes[i].line)!=DETAIL)?;
    // The body of a free skeleton is where its main bone is, even beside a larger abdomen.
    let body=o.anatomy.free().then(||{
        let [a,b]=o.anatomy.ends(0);
        (0..n).filter(|&i|!shapes[i].cut&&choice.place(shapes[i].line)!=DETAIL&&shapes[i].area>0.05*shapes[body].area)
            .map(|i|(i,(0..=8).filter(|k|contains(&shapes[i].poly,mix2(a,b,*k as f32/8.))).count())).filter(|v|v.1>4).max_by_key(|v|(v.1,n-v.0)).map(|v|v.0)
    }).flatten().unwrap_or(body);
    // The bones of a free skeleton: those of the middle, and each limb that is on both flanks.
    let free=o.anatomy.free();
    let limbs=if free{o.anatomy.limbs()}else{vec![]};
    let every:Vec<usize>=(0..o.anatomy.bones.len()).collect();
    // How much of a shape is on the middle bones, then on each limb.
    let shares=|s:&Shape|{
        let mut v=vec![0f32;limbs.len()+1];
        for (b,w) in o.anatomy.covered(&|p|contains(&s.poly,p),s.b,&every){v[limbs.iter().position(|l|l.contains(&b)).map_or(0,|k|k+1)]+=w;}
        v
    };
    let active=o.anatomy.active()&&!free;
    let bones=active.then(||bones(o)).flatten();
    let votes=|s:&Shape,(a,z):&(Vec<V3>,Vec<V3>)|{
        let mut v=[0f32;6];
        let [l,b,r,t]=s.b;
        for x in 0..14{for y in 0..14{
            let p=[l+(r-l)*(x as f32+0.5)/14.,b+(t-b)*(y as f32+0.5)/14.];
            if !contains(&s.poly,p){continue}
            let near=(0..16).min_by(|&i,&j|seg_dist(p,a[i],z[i]).total_cmp(&seg_dist(p,a[j],z[j]))).unwrap();
            v[GROUPS.iter().position(|g|g.contains(&near)).unwrap()]+=1.;
        }}
        v
    };
    // A bird with open wings, and a large shape on its body where the arm is: the wing at rest.
    let rest=bones.as_ref().filter(|_|o.anatomy.kind==3&&choice.pieces.iter().any(|p|p.kind==pieces::WING)&&!choice.places.contains(&FOLD)).and_then(|k|(0..n).find(|&i|{
        let s=&shapes[i];
        if i==body||s.cut||choice.place(s.line)!=AUTO||s.area<0.12*shapes[body].area||s.within(&shapes[body])<0.6{return false}
        let v=votes(s,k);
        v[2]+v[3]>v[1]+v[4]+v[5]
    })).map(|i|shapes[i].line);
    let place=|s:&Shape|if s.cut{BOTH}else if rest==Some(s.line){FOLD}else{choice.place(s.line)};
    shapes[body].axis=None;
    // What hangs from the body down to the ground, or most of the way when a foot is raised.
    let floor=shapes.iter().map(|s|s.b[1]).fold(f32::MAX,f32::min);
    let mut hangs:Vec<bool>=(0..n).map(|i|{
        let (s,p)=(&shapes[i],&shapes[body]);
        if i==body||matches!(place(s),DETAIL|MIDDLE|FOLD){return false}
        if s.cut{return true}
        let (w,h)=(s.b[2]-s.b[0],s.b[3]-s.b[1]);
        let under=p.b[1]-floor;
        if under<0.4||s.b[1]>p.b[1]-0.3*under||s.b[3]>p.b[3]-0.05||s.c[1]>p.c[1]||s.area>0.6*p.area||h<0.5*w{return false}
        let near=s.poly.iter().step_by(2).flat_map(|a|p.poly.iter().step_by(2).map(|b|dist(*a,*b))).fold(f32::MAX,f32::min);
        // A hanging tail starts from the very end of the body, and from its upper half.
        let at=(root(s,p)[0]-p.b[0])/(p.b[2]-p.b[0]);
        let down=s.b[1]<floor+0.7;
        // Under the round ends of a body, a leg may stop well before its outline.
        near<0.5f32.max(if down{0.5}else{0.3}*under)&&((0.06..0.94).contains(&at)||down&&(0.0..1.0).contains(&at)||down&&s.b[3]<p.c[1]&&(-0.12..1.12).contains(&at))
    }).collect();
    // An abdomen or a tail close to the ground is no leg when it has a bone of its own.
    let apart:Vec<bool>=(0..n).map(|i|free&&!limbs.is_empty()&&i!=body&&!shapes[i].cut&&place(&shapes[i])==AUTO&&{
        let v=o.anatomy.covered(&|p|contains(&shapes[i].poly,p),shapes[i].b,&every);
        v.iter().max_by(|a,b|a.1.total_cmp(&b.1)).is_some_and(|b|b.0>0&&b.1>0.45&&!o.anatomy.bones[b.0].both)
    }).collect();
    let apart:Vec<bool>=(0..n).map(|i|apart[i]||active&&i!=body&&!shapes[i].cut&&place(&shapes[i])==AUTO&&on_tail(o,&shapes[i])>0.6).collect();
    for i in 0..n{if apart[i]{hangs[i]=false;}}
    let limbed=|i:usize|free&&place(&shapes[i])==AUTO&&shares(&shapes[i])[0]<0.35;
    // A foot drawn on its own is not a leg: it goes with the one it ends.
    for i in 0..n{
        let s=&shapes[i];
        if hangs[i]&&!s.cut&&(0..n).any(|j|{
            let q=&shapes[j];let h=q.b[3]-q.b[1];
            j!=i&&hangs[j]&&s.b[3]<q.b[1]+0.5*h&&s.b[3]-s.b[1]<0.5*h&&s.touches(q)>0.
        }){hangs[i]=false;}
    }
    let sole=|j:usize|{
        let s=&shapes[j];
        let low:Vec<P2>=s.poly.iter().copied().filter(|p|p[1]<=s.b[1]+0.08*(s.b[3]-s.b[1])).collect();
        [0,1].map(|k|low.iter().map(|p|p[k]).sum::<f32>()/low.len() as f32)
    };
    let mut keep=vec![false;n];
    for i in if o.anatomy.free(){0}else{body}..n{
        keep[i]=i==body||match place(&shapes[i]){
            DETAIL=>false,
            MIDDLE|BOTH|FOLD=>true,
            _=>{
                let limit=if shapes[i].axis.is_some(){0.97}else{0.8};
                // Two legs may be drawn almost one over the other.
                !(0..i).any(|j|keep[j]&&!shapes[j].cut&&shapes[i].within(&shapes[j])>=if hangs[i]&&hangs[j]{0.97}else{limit})
            }
        };
    }
    // Over two legs, a foot goes to the one that ends there; the feet share the legs out.
    let mut feet:Vec<(f32,usize,usize)>=vec![];
    for i in 0..n{
        let s=&shapes[i];
        if hangs[i]||i==body||s.cut||!keep[i]{continue}
        for j in 0..n{
            let q=&shapes[j];
            if j!=i&&keep[j]&&hangs[j]&&s.c[1]<q.b[1]+0.4*(q.b[3]-q.b[1])&&(s.touches(q)>0.||s.within(q)>0.3){feet.push((dist(sole(j),s.c),i,j));}
        }
    }
    feet.sort_by(|a,b|a.0.total_cmp(&b.0));
    let mut ends:Vec<Option<usize>>=vec![None;n];
    for &(_,i,j) in &feet{if ends[i].is_none()&&!ends.contains(&Some(j)){ends[i]=Some(j);}}
    // Two feet close together: swapped when that leaves both nearer to their legs.
    let far_off=|i:usize,j:Option<usize>|feet.iter().find(|f|f.1==i&&Some(f.2)==j).map_or(f32::MAX,|f|f.0*f.0);
    for i in 0..n{for k in 0..i{
        let (a,b)=(ends[i],ends[k]);
        if a.is_some()&&b.is_some()&&far_off(i,b)+far_off(k,a)<far_off(i,a)+far_off(k,b){ends[i]=b;ends[k]=a;}
    }}
    for &(_,i,j) in &feet{if ends[i].is_none(){ends[i]=Some(j);}}
    // From the body outwards, following contacts.
    let mut order=vec![body];
    let mut parent=vec![usize::MAX;n];
    let mut waiting:Vec<usize>=(0..n).filter(|&i|keep[i]&&i!=body).collect();
    while !waiting.is_empty(){
        let mut best=(-1.,0,body);
        for (w,&i) in waiting.iter().enumerate(){for &j in &order{
            // A leg hangs from the body, even if it also touches the one beside it.
            if hangs[i]&&j!=body||apart[i]&&(hangs[j]||limbed(j)&&j!=body)||ends[i].is_some_and(|k|k!=j){continue}
            let t=shapes[i].touches(&shapes[j]).max(if hangs[i]||ends[i].is_some(){0.01}else{0.});
            let bonus=if t>0.&&j==body&&shapes[i].axis.is_some(){1.}else{0.};
            let t=if t>0.{t+bonus+shapes[i].area*0.1}else{0.};
            if t>best.0{best=(t,w,j);}
        }}
        let i=waiting.remove(best.1);
        parent[i]=best.2;order.push(i);
    }
    // In the middle, or on the flanks?
    let ground=shapes.iter().map(|s|s.b[1]).fold(f32::MAX,f32::min);
    let mut side=vec![Side3::Middle;n];
    for &i in order.iter().skip(1){
        let (s,p)=(&shapes[i],&shapes[parent[i]]);
        if side[parent[i]]!=Side3::Middle{side[i]=Side3::Both;}
        let (w,h)=(s.b[2]-s.b[0],s.b[3]-s.b[1]);
        let over=s.within(p);
        // A neck carries something big: it is in the middle.
        let carries=!hangs[i]&&order.iter().any(|&k|k!=i&&shapes[k].area>if parent[k]==i{0.5}else{0.8}*s.area
            &&(parent[k]==i||k!=parent[i]&&side[k]==Side3::Middle&&shapes[k].axis.is_none()&&s.touches(&shapes[k])>0.06));
        // A neck that comes down to graze carries the head at its lower end.
        let grazes=hangs[i]&&!s.cut&&root(s,p)[0]>p.b[0]+0.85*(p.b[2]-p.b[0])&&order.iter().any(|&k|parent[k]==i&&shapes[k].axis.is_none()&&shapes[k].area>0.6*s.area);
        let leg=!grazes&&hangs[i]||!hangs[i]&&s.b[1]<ground+0.7&&s.b[3]<p.b[3]-0.05&&h>w*0.6&&s.area<0.6*p.area;
        let arm=parent[i]==body&&over>0.33&&s.area<0.35*p.area;
        // An ear drawn on a body in one piece is toward the nose; at the other end, it is a tail.
        let ear=h>w&&(parent[i]!=body||root(s,p)[0]>p.c[0])&&over>0.05&&s.b[3]>p.b[3]-0.06*half_height(p)&&s.area<if parent[i]==body{0.12}else{0.35}*p.area;
        if !carries&&(leg&&!apart[i]||arm&&!(apart[i]&&!ear&&s.area>0.2*p.area)||ear){side[i]=Side3::Both;}
        // A raised leg or an antenna, by its bones.
        if free&&!carries&&place(s)==AUTO&&shares(s)[0]<0.35{side[i]=Side3::Both;}
        match place(s){MIDDLE=>side[i]=Side3::Middle,BOTH|FOLD=>side[i]=Side3::Both,_=>{}}
    }
    // The limb of each shape, from the skeleton.
    let mut limb=vec![None;n];
    if let Some(k)=&bones{for &i in &order{
        if side[i]==Side3::Middle{continue}
        if side[parent[i]]!=Side3::Middle{limb[i]=limb[parent[i]];continue}
        if place(&shapes[i])==FOLD&&o.anatomy.kind==3{limb[i]=Some(2);continue}
        let v=votes(&shapes[i],k);
        let (arm,leg)=(v[2]+v[3],v[4]+v[5]);
        // On the head, it follows the head.
        if v[1]<=arm+leg&&arm+leg>0.{limb[i]=Some(if arm>leg{2}else{4});}
    }}
    // The legs by their place along the body, the hind ones first, whatever the skeleton is near.
    let across=|i:usize|{let p=&shapes[parent[i]];(root(&shapes[i],p)[0]-p.b[0])/(p.b[2]-p.b[0])};
    let mut legs:Vec<usize>=order.iter().copied().filter(|&i|hangs[i]&&side[i]==Side3::Both).collect();
    legs.sort_by(|a,b|across(*a).total_cmp(&across(*b)));
    if active&&o.anatomy.kind==3{for &i in &legs{limb[i]=Some(4);}}
    if free{
        for &i in order.iter().skip(1){
            if side[i]==Side3::Middle||side[parent[i]]!=Side3::Middle{continue}
            let v=shares(&shapes[i]);
            limb[i]=(1..v.len()).filter(|&k|v[k]>0.2).max_by(|&a,&b|v[a].total_cmp(&v[b])).map(|k|k-1);
        }
        // As many legs as the skeleton has, drawn once or twice: each one gets its own.
        let mut down:Vec<usize>=(0..limbs.len()).filter(|&k|{
            let l=&limbs[k];let top=o.anatomy.ends(l[0])[0][1];
            let low=l.iter().map(|&b|o.anatomy.ends(b)[1][1]).fold(f32::MAX,f32::min);
            low<top-0.6
        }).collect();
        down.sort_by(|a,b|o.anatomy.ends(limbs[*a][0])[0][0].total_cmp(&o.anatomy.ends(limbs[*b][0])[0][0]));
        if !down.is_empty()&&legs.len()%down.len()==0&&legs.len()/down.len()<=2{
            let each=legs.len()/down.len();
            for (at,&i) in legs.iter().enumerate(){limb[i]=Some(down[at/each]);}
        }
    }
    let split=match legs.len(){
        // Two that are far apart are a front leg and a hind one, each standing for both flanks.
        // A body in one line is longer than its trunk: the head and the neck count.
        2 if shapes[legs[0]].cut&&shapes[legs[1]].cut=>{
            let p=&shapes[body];
            let gap=(shapes[legs[1]].c[0]-shapes[legs[0]].c[0]).abs()/(p.b[2]-p.b[0]);
            (gap.max(across(legs[1])-across(legs[0]))>0.34).then_some(1)
        }
        2=>(across(legs[1])-across(legs[0])>0.45).then_some(1),
        3=>Some(if across(legs[1])-across(legs[0])<across(legs[2])-across(legs[1]){2}else{1}),
        4=>Some(2),
        _=>None
    }.filter(|_|!free&&o.anatomy.kind!=3&&o.anatomy.kind!=1);
    if let (true,Some(k))=(active&&o.anatomy.kind==2,split){for (at,&i) in legs.iter().enumerate(){limb[i]=Some(if at<k{4}else{2});}}
    else if active&&o.anatomy.kind==2&&legs.len()==2{limb[legs[1]]=limb[legs[0]];}
    // What hangs from a leg moves with it.
    if active||free{for &i in order.iter().skip(1){if side[i]!=Side3::Middle&&side[parent[i]]!=Side3::Middle{limb[i]=limb[parent[i]];}}}
    // Both legs drawn, one slightly behind the other: one for each flank.
    let first:Vec<usize>=order.iter().copied().skip(1).filter(|&i|side[i]==Side3::Both&&side[parent[i]]==Side3::Middle&&(shapes[i].cut||place(&shapes[i])==AUTO)).collect();
    let mut pairs:Vec<(f32,usize,usize)>=vec![];
    for (k,&i) in first.iter().enumerate(){for &j in &first[k+1..]{
        // Neither the length of a leg nor its shape matter: one may be bent or raised.
        if hangs[i]&&hangs[j]{
            let at=|k:usize|legs.iter().position(|l|*l==k).unwrap();
            let together=if free{limb[i]==limb[j]}else{match split{Some(k)=>(at(i)<k)==(at(j)<k),None=>legs.len()==2||(across(i)-across(j)).abs()<0.3}};
            if together{pairs.push(((across(i)-across(j)).abs(),i,j));}
            continue
        }
        if hangs[i]!=hangs[j]||parent[i]!=parent[j]||limb[i].is_some()&&limb[j].is_some()&&limb[i]!=limb[j]{continue}
        let (s,q,p)=(&shapes[i],&shapes[j],&shapes[parent[i]]);
        let (a,b)=(root(s,p),root(q,p));
        let gap=(a[0]-b[0]).abs()/(p.b[2]-p.b[0]);
        let like=(s.area/q.area).ln().abs()<0.9&&(s.b[1]-q.b[1]).abs()<0.35*(s.b[3]-s.b[1])&&s.axis.is_some()==q.axis.is_some();
        if like&&gap<0.27{pairs.push((gap,i,j));}
    }}
    pairs.sort_by(|a,b|a.0.total_cmp(&b.0));
    let mut twin=vec![None;n];
    for (_,i,j) in pairs{
        if side[i]!=Side3::Both||side[j]!=Side3::Both{continue}
        (twin[i],twin[j])=(Some(j),Some(i));
        // The skeleton tells which one is near; else the first one drawn.
        let near=match (&bones,limb[i]){
            (Some(k),Some(g))=>{
                let (a,b)=(votes(&shapes[i],k),votes(&shapes[j],k));
                a[g]+b[g+1]>=b[g]+a[g+1]
            }
            _=>shapes[i].line<shapes[j].line
        };
        (side[i],side[j])=if near{(Side3::Near,Side3::Far)}else{(Side3::Far,Side3::Near)};
    }
    for k in 1..order.len(){
        let i=order[k];
        if side[i]==Side3::Both&&side[parent[i]]!=Side3::Middle{side[i]=side[parent[i]];}
    }
    // Wings at rest, and what hangs from them.
    let mut fold=vec![false;n];
    for &i in &order{
        fold[i]=side[i]!=Side3::Middle&&match place(&shapes[i]){
            FOLD=>true,
            AUTO=>!shapes[i].cut&&(parent[i]!=usize::MAX&&fold[parent[i]]||o.anatomy.kind==3&&limb[i]==Some(2)),
            _=>false
        };
    }
    Some(Plan{ink,shapes,order,parent,side,limb,fold,twin})
}
/// Lines of the profile that became volumes, and their flank: 0 middle, 2 both, 1 near, -1 far.
#[cfg(test)]
pub fn flanks(o:&Object3D)->Vec<(usize,bool,i8,Option<usize>)>{
    plan(o).map_or(vec![],|p|p.order.iter().map(|&i|(p.shapes[i].line,p.shapes[i].cut,match p.side[i]{Side3::Middle=>0,Side3::Both=>2,Side3::Near=>1,Side3::Far=>-1},p.limb[i])).collect())
}
/// The profile shows the wings at rest.
pub fn folds(o:&Object3D)->bool{plan(o).is_some_and(|p|p.fold.contains(&true))}

/// What the profile adds on the other flank, a little behind, where the drawing does not hide it.
pub fn twins(o:&Object3D,shift:P2)->Vec<Vec<P2>>{
    let Some(p)=plan(o) else{return vec![]};
    let mut out=vec![];
    for &i in p.order.iter().filter(|&&i|p.side[i]==Side3::Both){
        let mut ring=resample(&p.shapes[i].poly.iter().chain(&p.shapes[i].poly[..1]).map(|q|[q[0]+shift[0],q[1]+shift[1]]).collect::<Vec<_>>(),257);
        let hidden=|q:P2|p.order.iter().any(|&k|contains(&p.shapes[k].poly,q));
        // Begins behind something, so that no line is cut in two.
        if let Some(k)=ring.iter().position(|q|hidden(*q)){ring.pop();ring.rotate_left(k);ring.push(ring[0]);}
        let mut run=vec![];
        for q in ring{
            if !hidden(q){run.push(q);continue}
            if run.len()>2{out.push(std::mem::take(&mut run));}
            run.clear();
        }
        if run.len()>2{out.push(run);}
    }
    out
}
/// Front and hind limbs (arms, legs) drawn only once: the other flank borrows their joints.
pub fn once(o:&Object3D)->[bool;2]{
    if o.anatomy.free(){return [true;2]}
    let Some(p)=plan(o) else{return [true;2]};
    [2,4].map(|g|!p.order.iter().any(|&i|p.limb[i]==Some(g)&&p.side[i]==Side3::Far))
}
pub fn mirror_skeleton(o:&mut Object3D){
    if !o.anatomy.active()||o.anatomy.free(){return}
    let once=once(o);
    for (k,(near,far)) in [([4,5,6,17],[7,8,9,18]),([10,11,12,19],[13,14,15,20])].into_iter().enumerate(){
        if once[k]{for (a,b) in near.into_iter().zip(far){o.anatomy.points[b]=o.anatomy.points[a];}}
    }
}

/// What the front view says about widths.
struct Front{side:Side}
impl Front{
    /// Half width of the figure at height `y`, for a middle shape going from `b` to `t`.
    fn half(&self,s:&Shape,y:f32)->Option<f32>{
        let (b,t)=(s.b[1],s.b[3]);
        self.side.shapes.iter().filter(|p|{
            let h=p.b[3]-p.b[1];
            let common=t.min(p.b[3])-b.max(p.b[1]);
            p.b[0]<0.&&p.b[2]>0.&&if s.axis.is_some(){
                // A neck or a tail stays round, unless it was drawn from the front too.
                common>0.75*(t.max(p.b[3])-b.min(p.b[1]))
            }else{common>0.6*h||h>5.5}
        }).filter_map(|p|{
            // Legs of a single outline are not the body.
            let cuts=cuts(&p.poly,y);
            cuts.iter().find(|c|c.0<=0.&&c.1>=0.).or(cuts.last()).map(|c|c.0.abs().max(c.1.abs()))
        }).reduce(f32::max)
    }
    /// The same thing of a flank, as the front view shows it.
    fn own(&self,s:&Shape)->Option<&Shape>{
        self.side.shapes.iter().filter(|p|{
            let w=p.b[2]-p.b[0];
            let common=s.b[3].min(p.b[3])-s.b[1].max(p.b[1]);
            p.c[0].abs()>0.3*w&&common>0.45*(s.b[3].max(p.b[3])-s.b[1].min(p.b[1]))
        }).min_by(|a,b|{
            let off=|p:&Shape|(p.b[1]-s.b[1]).abs()+(p.b[3]-s.b[3]).abs()+0.6*(s.thick/p.thick).ln().abs();
            off(a).total_cmp(&off(b))
        })
    }
    /// Distance from the middle of something on a flank, at height `y`.
    fn away(&self,s:&Shape,y:f32)->Option<f32>{
        if let Some(p)=self.own(s){
            let q=p.b[1]+(y-s.b[1])/(s.b[3]-s.b[1])*(p.b[3]-p.b[1]);
            return Some(span(&p.poly,q).map_or(p.c[0],|v|(v.0+v.1)*0.5).abs())
        }
        let big=self.side.shapes.iter().find(|p|p.b[3]-p.b[1]>5.5)?;
        let cuts=cuts(&big.poly,y);
        (cuts.len()>1).then(||{let c=cuts[cuts.len()-1];((c.0+c.1)*0.5).abs()})
    }
}
/// The stretches of a horizontal line that are inside an outline.
fn cuts(poly:&[P2],y:f32)->Vec<(f32,f32)>{
    let mut v=vec![];
    for i in 0..poly.len(){
        let [x,a]=poly[i];let [u,b]=poly[(i+1)%poly.len()];
        if (a>y)!=(b>y){v.push(x+(y-a)*(u-x)/(b-a));}
    }
    v.sort_by(f32::total_cmp);
    v.chunks_exact(2).map(|c|(c[0],c[1])).collect()
}

/// An inflated outline whose two sheets are joined all along the rim.
pub(super) fn inflate(poly:&[P2],round:f32)->(Vec<V3>,Vec<[u32;3]>){
    let (v,mut t)=crate::ink::puff(poly,round);
    let mut twin:HashMap<(u32,u32),[u32;2]>=HashMap::new();
    for (i,p) in v.iter().enumerate(){
        let e=twin.entry((p[0].to_bits(),p[1].to_bits())).or_insert([i as u32;2]);
        if p[2]<v[e[0] as usize][2]{e[0]=i as u32;}
        if p[2]>v[e[1] as usize][2]{e[1]=i as u32;}
    }
    let mut edges:HashMap<(u32,u32),i32>=HashMap::new();
    for t in &t{for k in 0..3{*edges.entry((t[k],t[(k+1)%3])).or_default()+=1;}}
    let other=|i:u32|{let p=v[i as usize];let e=twin[&(p[0].to_bits(),p[1].to_bits())];if e[0]==i{e[1]}else{e[0]}};
    let mut open:Vec<(u32,u32)>=edges.keys().copied().filter(|&(a,b)|!edges.contains_key(&(b,a))&&v[a as usize][2]+v[b as usize][2]<0.).collect();
    open.sort_unstable();
    for (a,b) in open{
        let (c,d)=(other(a),other(b));
        if a!=c{t.push([b,a,c]);}
        if b!=d{t.push([b,c,d]);}
    }
    (v,t)
}

pub fn build(o:&Object3D)->Option<Solid>{
    let Plan{ink,shapes,order,parent,side,limb,fold,twin}=plan(o)?;
    let pieces=o.side.as_ref().map_or(&[][..],|s|&s.pieces);
    let hidden=|i:usize|fold[i]&&pieces.iter().any(|p|p.kind==pieces::WING)&&!o.folded;
    let free=o.anatomy.free();
    let active=o.anatomy.active()&&!free;
    let bones=bones(o)?;
    // With a free skeleton, each shape is carried by the bones it covers.
    let (limbs,middle)=if free{(o.anatomy.limbs(),o.anatomy.middle())}else{(vec![],vec![])};
    let trunk=free.then(||{let s=&shapes[order[0]];o.anatomy.covered(&|p|contains(&s.poly,p),s.b,&middle).into_iter().max_by(|a,b|a.1.total_cmp(&b.1)).map(|b|b.0)}).flatten();
    let borne=|i:usize,flank:usize|->Mask{
        use crate::anatomy::{far,slot};
        let v=match limb[i]{
            Some(k)=>carried(o,&shapes[i],&limbs[k],None),
            None=>carried(o,&shapes[i],&middle,trunk.filter(|_|i!=order[0]))
        };
        v.into_iter().map(|b|if flank==1&&o.anatomy.bones[b].both{far(b)}else{slot(b)}).collect::<Mask>().or_main()
    };
    let strength=o.profile_strength.unwrap_or(1.).clamp(0.,1.);
    let front=(strength>0.&&!o.profile.is_empty()).then(||Front{side:Side::new(&weld(&o.profile,|_|false).0)}).filter(|f|!f.side.shapes.is_empty());
    let gain=|y:f32|{
        let u=((0.5-y/7.65-0.16)*3.).clamp(0.,2.);
        let j=(u as usize).min(1);
        1.+o.depth_zones[j]*(1.-u+j as f32)+o.depth_zones[j+1]*(u-j as f32)
    };
    // Everything in the middle first: the flanks lean on it.
    let mut parts:Vec<Part>=vec![];
    let mut near:Vec<Option<usize>>=vec![None;shapes.len()];
    let mut far:Vec<Option<usize>>=vec![None;shapes.len()];
    let extent=o.ink.iter().flatten().map(|p|p[0].abs().max(p[1].abs())).fold(4.2,f32::max)*2.1;
    let sheet=||Raster::new([-extent*0.5;2],extent,600);
    let mut flesh=sheet();
    let share=|s:&Shape,inward:f32|{
        // How much of a middle shape follows the head.
        let (mut head,mut all)=(0.,0.);
        for p in s.poly.iter().map(|p|mix2(*p,s.c,inward)){
            let near=(0..4).min_by(|&i,&j|seg_dist(p,bones.0[i],bones.1[i]).total_cmp(&seg_dist(p,bones.0[j],bones.1[j]))).unwrap();
            all+=1.;if near==3{head+=1.;}
        }
        head/all
    };
    let mut masks=vec![Mask::low(1);shapes.len()];
    for &i in order.iter().filter(|&&i|side[i]==Side3::Middle){
        let s=&shapes[i];
        let on=if parent[i]==usize::MAX{Mask::default()}else{masks[parent[i]]};
        if free{masks[i]=borne(i,0);}
        if active{
            // A head drawn in one line with the body still turns.
            let whole=i==order[0]&&share(s,0.)>0.06;
            let h=share(s,0.4);
            let on=on&!TAIL;
            masks[i]=if i!=order[0]&&(on.is_empty()||on_tail(o,s)>0.5){TAIL}else if whole{SPINE}else if on==SKULL||i!=order[0]&&h>0.6{SKULL}else if h<0.12{BACK}else{SPINE};
            // Drawn in one line with the body, the tail still turns.
            if let Some(t)=o.anatomy.tail().filter(|_|i==order[0]){
                if (0..24).filter(|k|contains(&s.poly,mix2(t[k/8],t[k/8+1],(*k%8) as f32/8.+0.06))).count()>14{masks[i]|=TAIL;}
            }
        }
        let (verts,tris,axis)=if let Some((axis,radii))=&s.axis{
            let path:Vec<V3>=axis.iter().map(|p|[p[0],p[1],0.]).collect();
            let (v,t)=sweep(&path,radii);(v,t,path)
        }else{
            let (v,t)=inflate(&s.poly,o.roundness);
            (v,t,vec![[s.c[0],s.c[1],0.]])
        };
        let mut verts=verts;
        // As thick at each height as the front view is wide.
        const ROWS:usize=48;
        let k=if s.axis.is_some(){1.}else{0.85};
        let row=|y:f32|(((y-s.b[1])/(s.b[3]-s.b[1])*ROWS as f32) as usize).min(ROWS-1);
        let mut most=[0f32;ROWS];
        for p in &verts{let r=row(p[1]);most[r]=most[r].max(p[2].abs()*k);}
        let peak=most.iter().copied().fold(0.01,f32::max);
        let mut stretch=[1f32;ROWS];
        if let Some(f)=&front{
            let mut last=None;
            for r in 0..ROWS{
                let y=s.b[1]+(r as f32+0.5)/ROWS as f32*(s.b[3]-s.b[1]);
                let v=f.half(s,y).filter(|_|most[r]>0.12*peak).map(|w|(w/most[r]).clamp(0.12,6.));
                if let Some(v)=v.or(last){stretch[r]=1.+(v-1.)*strength;last=Some(v);}
            }
            for _ in 0..3{let old=stretch;for r in 0..ROWS{stretch[r]=old[r]*0.5+(old[r.saturating_sub(1)]+old[(r+1).min(ROWS-1)])*0.25;}}
        }
        for p in &mut verts{
            let f=((p[1]-s.b[1])/(s.b[3]-s.b[1])*ROWS as f32-0.5).clamp(0.,ROWS as f32-1.);
            let a=f as usize;let b=(a+1).min(ROWS-1);
            p[2]*=k*(stretch[a]+(stretch[b]-stretch[a])*(f-a as f32))*gain(p[1]);
        }
        near[i]=Some(parts.len());far[i]=near[i];
        for t in &tris{flesh.tri(t.map(|k|verts[k as usize]),1);}
        parts.push(Part{piece:crate::paint::LINE+s.line as u32,verts,tris,mask:masks[i],label:parts.len() as u16+1,dark:false,bone:None,creases:vec![],axis});
    }
    let half=|p:P2|{let (z,id)=flesh.look(p);if id>0{-z}else{0.}};
    // A shape of the flanks: its volume, still in the middle, its line, its thickness, and how far
    // from the middle it goes, against the flank it lies on, without touching its twin.
    let flank_shape=|i:usize|{
        let (s,p)=(&shapes[i],parent[i]);
        let hung=side[p]!=Side3::Middle;
        let ear=(active||free)&&limb[i].is_none()||!hung&&s.axis.is_none()&&s.c[1]>shapes[p].c[1]&&s.area<0.35*shapes[p].area;
        let (verts,tris,axis,thick)=if let Some((axis,radii))=&s.axis{
            let (mut axis,mut radii)=(axis.clone(),radii.clone());
            // From the attached end to the free end.
            let start=root(s,&shapes[p]);
            if dist(axis[32],start)<dist(axis[0],start){axis.reverse();radii.reverse();}
            let path:Vec<V3>=axis.iter().map(|p|[p[0],p[1],0.]).collect();
            let r=radii.iter().sum::<f32>()/33.;
            let (v,t)=sweep(&path,&radii);(v,t,path,r)
        }else{
            let (mut v,t)=inflate(&s.poly,o.roundness);
            let k=if ear{0.4}else{0.75};
            for p in &mut v{p[2]*=k;}
            // An ear is as wide as it was drawn from the front.
            if let Some(q)=front.as_ref().filter(|_|ear).and_then(|f|f.own(s)){
                const ROWS:usize=16;
                let row=|y:f32|(((y-s.b[1])/(s.b[3]-s.b[1])*ROWS as f32).max(0.) as usize).min(ROWS-1);
                let mut most=[0f32;ROWS];
                for p in &v{let r=row(p[1]);most[r]=most[r].max(p[2].abs());}
                let peak=most.iter().copied().fold(0.01,f32::max);
                let mut wide=[1f32;ROWS];
                for r in 0..ROWS{
                    let y=q.b[1]+(r as f32+0.5)/ROWS as f32*(q.b[3]-q.b[1]);
                    let w=span(&q.poly,y).map_or(0.,|c|(c.1-c.0)*0.5);
                    wide[r]=1.+((w/most[r].max(0.25*peak)).clamp(0.5,6.)-1.)*strength;
                }
                for _ in 0..2{let old=wide;for r in 0..ROWS{wide[r]=old[r]*0.5+(old[r.saturating_sub(1)]+old[(r+1).min(ROWS-1)])*0.25;}}
                for p in &mut v{
                    let f=((p[1]-s.b[1])/(s.b[3]-s.b[1])*ROWS as f32-0.5).clamp(0.,ROWS as f32-1.);
                    let a=f as usize;let b=(a+1).min(ROWS-1);
                    p[2]*=wide[a]+(wide[b]-wide[a])*(f-a as f32);
                }
            }
            let r=v.iter().map(|p|p[2].abs()).fold(0.,f32::max);
            (v,t,vec![[s.c[0],s.c[1],0.]],r)
        };
        let most=s.poly.iter().map(|p|mix2(*p,s.c,0.3)).filter(|q|contains(&shapes[p].poly,*q)).map(half).fold(half(root(s,&shapes[p])),f32::max);
        let base=if ear{(most*0.72).max(thick*1.1)}else{(most*1.05-thick*0.55).max(thick*1.06)};
        (verts,tris,axis,thick,base)
    };
    for &i in order.iter().filter(|&&i|side[i]!=Side3::Middle&&!hidden(i)){
        let s=&shapes[i];
        let p=parent[i];
        let hung=side[p]!=Side3::Middle;
        let slot=if side[i]==Side3::Far{far[p]}else{near[p]};
        let (mut verts,tris,mut axis,thick,own)=flank_shape(i);
        let base=if hung{slot.map_or(0.,|k|parts[k].axis.iter().min_by(|a,b|dist([a[0],a[1]],s.c).total_cmp(&dist([b[0],b[1]],s.c))).map_or(0.,|q|q[2].abs()))}
            // Both of a pair are as far from the middle, even if one was drawn shorter.
            else{twin[i].map_or(own,|t|own.max(flank_shape(t).4))};
        let depth=|y:f32|{
            let auto=base;
            let f=front.as_ref().and_then(|f|f.away(s,y)).map_or(auto,|z|z.max(thick*0.5));
            auto+(f-auto)*strength
        };
        // Along a limb, the distance changes slowly.
        let rows:Vec<f32>=(0..=24).map(|k|depth(s.b[1]+(s.b[3]-s.b[1])*(k as f32+0.5)/25.)).collect();
        let mut soft=rows.clone();
        for _ in 0..6{let old=soft.clone();for k in 0..25{soft[k]=old[k]*0.5+(old[k.saturating_sub(1)]+old[(k+1).min(24)])*0.25;}}
        let place=|q:&mut V3|{
            let f=((q[1]-s.b[1])/(s.b[3]-s.b[1])*24.).clamp(0.,24.);
            let a=f as usize;let b=(a+1).min(24);
            q[2]=(q[2]-(soft[a]+(soft[b]-soft[a])*(f-a as f32)))*gain(q[1]);
        };
        for q in verts.iter_mut().chain(&mut axis){place(q);}
        let host=if masks[p]==TAIL{TAIL}else{masks[p]&!TAIL};
        let mask=|flank:usize|match limb[i]{
            _ if free=>borne(i,flank),
            _ if !active=>Mask::low(1),
            None=>if host==SPINE||host==BACK||host==TAIL{host}else{SKULL},
            Some(g) if hung=>Mask::bit(GROUPS[g+flank][2]),
            Some(g)=>GROUPS[g+flank].iter().copied().collect(),
        };
        masks[i]=mask(0);
        for flank in 0..2{
            if side[i]==[Side3::Far,Side3::Near][flank]{continue}
            let turn=|v:&V3|if flank==0{*v}else{[v[0],v[1],-v[2]]};
            let at=if flank==0{near[p]}else{far[p]};
            let label=at.filter(|_|hung).map_or(parts.len() as u16+1,|k|parts[k].label);
            *(if flank==0{&mut near[i]}else{&mut far[i]})=Some(parts.len());
            let tris=tris.iter().map(|t|if flank==0{*t}else{[t[0],t[2],t[1]]}).collect();
            parts.push(Part{piece:crate::paint::LINE+s.line as u32,verts:verts.iter().map(turn).collect(),tris,mask:mask(flank),label,dark:false,
                bone:None,creases:vec![],axis:axis.iter().map(turn).collect()});
        }
    }

    // The rest of the drawing lies on the near flank, and on the other one.
    let mut paper=sheet();
    for (k,p) in parts.iter().enumerate(){for t in &p.tris{paper.tri(t.map(|i|p.verts[i as usize]),k as u32+1);}}
    let volume:Vec<usize>=order.iter().map(|&i|shapes[i].line).collect();
    let across=|k:usize|->Option<usize>{
        let i=(0..shapes.len()).find(|&i|near[i]==Some(k))?;
        if side[i]==Side3::Middle||side[i]==Side3::Both{far[i]}else{None}
    };
    let mut details=vec![];
    for (i,l) in ink.iter().enumerate(){
        if volume.contains(&i)||l.len()<2{continue}
        // Feathers of a wing that is not there.
        if order.iter().any(|&k|hidden(k)&&l.iter().filter(|p|contains(&shapes[k].poly,**p)).count()*10>=l.len()*7){continue}
        let mut pts=vec![];
        for w in l.windows(2){
            let n=((dist(w[0],w[1])/0.04).ceil() as usize).max(1);
            for j in 0..n{pts.push(mix2(w[0],w[1],j as f32/n as f32));}
        }
        pts.push(l[l.len()-1]);
        let laid:Vec<(V3,Option<usize>)>=pts.into_iter().map(|p|{
            let (z,id)=paper.look(p);
            ([p[0],p[1],if id>0{z}else{0.}],(id>0).then(||id as usize-1))
        }).collect();
        let mut other:Vec<(V3,Option<usize>)>=vec![];
        for (p,k) in &laid{
            match k.and_then(across){
                Some(t)=>other.push(([p[0],p[1],-p[2]],Some(t))),
                None=>if other.len()>1{details.push(std::mem::take(&mut other));}else{other.clear();}
            }
        }
        details.push(laid);
        if other.len()>1{details.push(other);}
    }
    let mut pivots=vec![[0.;3]];
    if active{
        pivots=bones.0.clone();
        for g in [2,4]{for flank in 0..2{
            let own=order.iter().copied().find(|&i|limb[i]==Some(g)&&!hidden(i)).and_then(|_|order.iter().copied()
                .filter(|&i|limb[i]==Some(g)&&!hidden(i)).find_map(|i|if flank==0{near[i]}else{far[i]}));
            let Some(k)=own else{continue};
            for &b in GROUPS[g+flank]{
                let p=[pivots[b][0],pivots[b][1]];
                pivots[b][2]=parts[k].axis.iter().min_by(|a,b|dist([a[0],a[1]],p).total_cmp(&dist([b[0],b[1]],p))).map_or(0.,|q|q[2]);
            }
        }}
    }
    let mut s=Solid{parts,details,pivots,ends:None,unit:1.,jump:0.85,tips:vec![],extra:vec![],arms:false,base:0,seats:vec![],fold:fold.contains(&true)};
    if free{free_joints(o,&mut s);}
    pieces::add(o,pieces,&half,&mut s);
    if let Some(t)=o.anatomy.tail().filter(|_|s.parts.iter().any(|p|p.mask.meets(TAIL))){
        let room=s.pivots.len().max(TAILS[2]+1);
        s.pivots.resize(room,[0.;3]);s.tips.resize(room,[0.;3]);
        // The joints before these keep the ends that the skeleton gives them.
        s.base=pieces::FIRST;
        for (k,j) in TAILS.into_iter().enumerate(){
            s.pivots[j]=[t[k][0],t[k][1],0.];s.tips[j]=[t[k+1][0],t[k+1][1],0.];
            s.extra.push((j,if k==0{0}else{TAILS[k-1]}));
        }
    }
    Some(s)
}
