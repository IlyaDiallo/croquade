// Library models in the object workshop. A model becomes two drawings (one closed
// outline per piece, seen from the front and from the side) that keep a link to the
// original volumes: retouching an outline bends the volume behind it, and the model
// keeps its own skeleton.
use crate::obj3d::*;
use crate::sketch::Lines;
use crate::solid::{self,Part,Raster,Solid,P2,bbox,contains,dist};
use serde::{Deserialize,Serialize};
use std::f32::consts::TAU;

/// One piece of the model and the outlines that draw it.
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Piece{
    pub bone:usize,
    pub parts:Vec<usize>,
    /// Line of each view that draws this piece.
    pub lines:[Option<usize>;2],
    /// Outlines before any retouch, in sheet coordinates.
    pub rest:[Vec<P2>;2],
    /// The same piece on the other side of the body.
    pub twin:Option<usize>,
    /// Hidden behind its twin on the first view.
    pub far:bool,
    /// How many of the parts are details riding along (teeth, claws).
    #[serde(default)]
    pub riders:usize,
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Link{
    /// Sheet pixels per model unit, and the model point at the middle of the sheet.
    pub scale:f32,
    pub centre:P2,
    /// The first view shows the animal from its side.
    pub sideways:bool,
    pub pieces:Vec<Piece>,
    /// How far each joint was moved by hand, in model units.
    #[serde(default)]
    pub offsets:Vec<V3>,
}

impl Link{
    pub fn sheet(&self,view:usize,p:P2)->P2{
        [150.+if view==0{p[0]-self.centre[0]}else{-p[0]}*self.scale,160.-(p[1]-self.centre[1])*self.scale]
    }
    pub fn model(&self,view:usize,p:P2)->P2{
        let u=(p[0]-150.)/self.scale;
        [if view==0{u+self.centre[0]}else{-u},self.centre[1]-(p[1]-160.)/self.scale]
    }
    pub fn piece_of(&self,view:usize,line:usize)->Option<usize>{
        self.pieces.iter().position(|p|p.lines[view]==Some(line))
    }
    /// Renumbers the lines of a view once one of them is gone.
    fn renumber(&mut self,view:usize,line:usize){
        for p in &mut self.pieces{
            p.lines[view]=match p.lines[view]{
                Some(i) if i==line=>None,
                Some(i) if i>line=>Some(i-1),
                other=>other,
            };
        }
    }
    fn drop_piece(&mut self,k:usize){
        self.pieces.remove(k);
        for p in &mut self.pieces{
            p.twin=match p.twin{Some(i) if i==k=>None,Some(i) if i>k=>Some(i-1),t=>t};
        }
    }
    pub fn offset(&self,bone:usize)->V3{self.offsets.get(bone).copied().unwrap_or([0.;3])}
    pub fn shift_joint(&mut self,bone:usize,d:V3){
        if self.offsets.len()<=bone{self.offsets.resize(bone+1,[0.;3]);}
        self.offsets[bone]=add(self.offsets[bone],d);
    }
    /// A bone found on both sides of the body (leg, arm, wing...).
    fn limb(&self,b:usize)->bool{
        let mut own=self.pieces.iter().filter(|p|p.bone==b).peekable();
        own.peek().is_some()&&own.all(|p|p.twin.is_some())
    }
    /// The same bone on the other side of the body.
    pub fn twin_bone(&self,b:usize)->Option<usize>{
        if !self.limb(b){return None}
        let p=self.pieces.iter().find(|p|p.bone==b)?;
        self.pieces.get(p.twin?).map(|p|p.bone).filter(|&t|t!=b)
    }
    /// Is this bone hidden behind its twin on the first view?
    pub fn far_bone(&self,b:usize)->bool{self.limb(b)&&self.pieces.iter().any(|p|p.bone==b&&p.far)}
    /// Lines of the skeleton between joints, for any pose: (bone, start, end). Limbs hang
    /// from the closest point of the spine; bones whose shapes were all removed are left out.
    pub fn bone_lines(&self,t:&Template,joints:&[V3],tips:&[V3])->Vec<(usize,V3,V3)>{
        let n=t.bones.len().min(joints.len());
        let mut shown=vec![false;n];
        for p in &self.pieces{
            let mut b=p.bone;
            while b<n&&!shown[b]{shown[b]=true;match t.bones[b].parent{Some(p)=>b=p,None=>break}}
        }
        let children=|b:usize|(0..n).filter(move|&c|t.bones[c].parent==Some(b));
        let mut out=vec![];
        for b in 0..n{
            if !shown[b]{continue}
            if let Some(p)=t.bones[b].parent{
                let mut from=joints[p];
                if self.limb(b)&&!self.limb(p){
                    let near=|a:V3,z:V3|{let d=sub(z,a);lerp(a,z,(dot(sub(joints[b],a),d)/dot(d,d).max(1e-9)).clamp(0.,1.))};
                    from=children(p).filter(|&c|shown[c]&&!self.limb(c)).map(|c|near(joints[p],joints[c]))
                        .min_by(|a,z|len(sub(*a,joints[b])).total_cmp(&len(sub(*z,joints[b])))).unwrap_or(from);
                }
                out.push((b,from,joints[b]));
                if !children(b).any(|c|shown[c]){out.push((b,joints[b],tips[b]));}
            }
        }
        out
    }
    /// The piece and everything attached further along the skeleton.
    pub fn attached(&self,t:&Template,k:usize)->Vec<usize>{
        let root=self.pieces[k].bone;
        let below=|mut b:usize|loop{
            if b==root{return true}
            match t.bones.get(b).and_then(|b|b.parent){Some(p)=>b=p,None=>return false}
        };
        (0..self.pieces.len()).filter(|&i|i==k||self.pieces[i].bone!=root&&below(self.pieces[i].bone)).collect()
    }
}

/// Takes a line out of a view; the piece it draws goes with it, on both views.
pub fn take_out(views:&mut [Lines;2],link:&mut Option<Link>,view:usize,line:usize){
    let mut gone=vec![(view,line)];
    if let Some(l)=link.as_mut(){
        if let Some(k)=l.piece_of(view,line){
            if let Some(other)=l.pieces[k].lines[1-view]{gone.push((1-view,other));}
            l.drop_piece(k);
        }
    }
    for (v,i) in gone{
        if i<views[v].len(){views[v].remove(i);}
        if let Some(l)=link.as_mut(){l.renumber(v,i);}
    }
    if link.as_ref().is_some_and(|l|l.pieces.is_empty()){*link=None;}
}

/// Outline of one volume, projected on two of its axes.
fn outline(p:&PartDef,axes:[usize;2])->Vec<P2>{
    let m=mm(&p.rot,&diag(p.radii));
    let (a,b)=(m[axes[0]],m[axes[1]]);
    let c=[p.center[axes[0]],p.center[axes[1]]];
    if p.prim==Prim::Ell{
        return (0..64).map(|k|{
            let t=TAU*k as f32/64.;
            let e=normalize(add(mul(a,t.cos()),mul(b,t.sin())));
            [c[0]+dot(a,e),c[1]+dot(b,e)]
        }).collect()
    }
    // Convex hull of the eight corners, with points along the edges.
    let mut pts:Vec<P2>=(0..8).map(|k|{
        let e=[0,1,2].map(|j|if k>>j&1==0{-1.}else{1.});
        [c[0]+dot(a,e),c[1]+dot(b,e)]
    }).collect();
    pts.sort_by(|p,q|p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1])));
    let mut hull:Vec<P2>=vec![];
    for round in 0..2{
        let start=hull.len();
        for &p in &pts{
            while hull.len()>=start+2{
                let (o,q)=(hull[hull.len()-2],hull[hull.len()-1]);
                if (q[0]-o[0])*(p[1]-o[1])-(q[1]-o[1])*(p[0]-o[0])<=1e-5{hull.pop();}else{break}
            }
            hull.push(p);
        }
        hull.pop();
        if round==0{pts.reverse();}
    }
    let n=hull.len();
    (0..n*12).map(|k|{
        let (p,q)=(hull[k/12],hull[(k/12+1)%n]);let f=(k%12) as f32/12.;
        [p[0]+(q[0]-p[0])*f,p[1]+(q[1]-p[1])*f]
    }).collect()
}

/// Outer outline of several overlapping shapes, as one closed line.
fn union(polys:&[Vec<P2>])->Vec<P2>{
    if polys.len()==1{return polys[0].clone()}
    let all:Vec<P2>=polys.iter().flatten().copied().collect();
    let b=bbox(&all);
    const N:usize=240;
    let step=(b[2]-b[0]).max(b[3]-b[1])/(N-6) as f32;
    let at=|x:usize,y:usize|[b[0]+(x as f32-3.)*step,b[1]+(y as f32-3.)*step];
    let mut inside=vec![false;N*N];
    for poly in polys{
        let q=bbox(poly);
        for y in 0..N{for x in 0..N{
            let p=at(x,y);
            if p[0]>=q[0]&&p[0]<=q[2]&&p[1]>=q[1]&&p[1]<=q[3]&&!inside[y*N+x]&&contains(poly,p){inside[y*N+x]=true;}
        }}
    }
    // Walk around the filled pixels and keep the longest loop.
    let mut next=vec![[usize::MAX;2];N*N];
    let mut starts=vec![];
    let mut join=|a:usize,b:usize|{if next[a][0]==usize::MAX{next[a][0]=b}else{next[a][1]=b};starts.push(a);};
    for y in 1..N-1{for x in 1..N-1{
        let i=y*N+x;
        if !inside[i]{continue}
        if !inside[i-N]{join(i,i+1);}
        if !inside[i+1]{join(i+1,i+1+N);}
        if !inside[i+N]{join(i+1+N,i+N);}
        if !inside[i-1]{join(i+N,i);}
    }}
    let mut best:Vec<usize>=vec![];
    for s in starts{
        let mut path=vec![];
        let mut i=s;
        loop{
            let slot=if next[i][0]!=usize::MAX{0}else if next[i][1]!=usize::MAX{1}else{break};
            path.push(i);
            let j=next[i][slot];
            next[i][slot]=usize::MAX;
            i=j;
        }
        if path.len()>best.len(){best=path;}
    }
    let mut pts:Vec<P2>=best.iter().map(|&i|{let p=at(i%N,i/N);[p[0]-step*0.5,p[1]-step*0.5]}).collect();
    let n=pts.len();
    if n<8{return polys[0].clone()}
    for _ in 0..8{
        let old=pts.clone();
        for k in 0..n{pts[k]=[0,1].map(|c|old[k][c]*0.4+(old[(k+n-1)%n][c]+old[(k+1)%n][c])*0.3);}
    }
    pts.push(pts[0]);
    let mut out=solid::resample(&pts,97);
    out.pop();
    out
}

/// Draws a model as two editable views. `None` when it has no volume.
pub fn draw(o:&Object3D)->Option<([Lines;2],Link)>{
    let t=o.template()?;
    let parts=o.parts(t);
    let keep:Vec<usize>=(0..parts.len()).filter(|&i|!parts[i].1).collect();
    if keep.is_empty(){return None}
    let biggest=|i:usize|parts[i].0.radii.iter().copied().fold(0.,f32::max);
    let bulk=|i:usize|parts[i].0.radii.iter().product::<f32>();
    // Share of the first volume that lies inside the second one.
    let overlap=|a:&PartDef,b:&PartDef|{
        let inv=inverse(&mm(&b.rot,&diag(b.radii)));
        let m=mm(&a.rot,&diag(a.radii));
        let (mut n,mut hit)=(0,0);
        for x in -2..=2{for y in -2..=2{for z in -2..=2{
            let e=[x as f32*0.45,y as f32*0.45,z as f32*0.45];
            if dot(e,e)>1.{continue}
            n+=1;
            let q=mv(&inv,sub(add(a.center,mv(&m,e)),b.center));
            if dot(q,q)<=1.{hit+=1;}
        }}}
        hit as f32/n.max(1) as f32
    };
    // Volumes of one bone that melt together make one piece; crests, horns or plates
    // that only touch it stay separate. Teeth and claws ride along with the closest piece.
    let mut order=keep.clone();
    order.sort_by(|&a,&b|bulk(b).total_cmp(&bulk(a)));
    type Group=(usize,Vec<usize>,Vec<usize>);
    let mut group:Vec<Group>=vec![];
    let mut small=vec![];
    for i in order{
        let p=&parts[i].0;
        let bone=p.bone;
        let peak=keep.iter().filter(|&&k|parts[k].0.bone==bone).map(|&k|biggest(k)).fold(0.,f32::max);
        let fused:Vec<usize>=group.iter().enumerate().filter(|(_,g)|g.0==bone && p.prim==Prim::Ell &&
            g.1.iter().any(|&k|parts[k].0.prim==Prim::Ell&&overlap(p,&parts[k].0)>0.26)).map(|(k,_)|k).collect();
        if !fused.is_empty(){
            let first=fused[0];
            for &k in fused[1..].iter().rev(){let g=group.remove(k);group[first].1.extend(g.1);}
            group[first].1.push(i);
        }else if p.prim==Prim::Ell && biggest(i)<0.24*peak{small.push(i);}
        else{group.push((bone,vec![i],vec![]));}
    }
    for i in small{
        let p=&parts[i].0;
        let near=|g:&Group|g.1.iter().map(|&k|{
            let q=&parts[k].0;
            len(mv(&inverse(&mm(&q.rot,&diag(q.radii))),sub(p.center,q.center)))
        }).fold(f32::MAX,f32::min);
        if let Some(g)=group.iter_mut().filter(|g|g.0==p.bone).min_by(|a,b|near(a).total_cmp(&near(b))){g.2.push(i);}
        else{group.push((p.bone,vec![i],vec![]));}
    }
    let mut lo=[f32::MAX;3];let mut hi=[f32::MIN;3];
    for &i in &keep{
        let p=&parts[i].0;
        let m=mm(&p.rot,&diag(p.radii));
        for k in 0..3{
            let r=if p.prim==Prim::Ell{len(m[k])}else{m[k].iter().map(|v|v.abs()).sum()};
            lo[k]=lo[k].min(p.center[k]-r);hi[k]=hi[k].max(p.center[k]+r);
        }
    }
    let sideways=t.eyes.is_some_and(|e|e.fwd[0].abs()>0.7);
    let wide=(hi[0]-lo[0]).max(2.*hi[2].abs().max(lo[2].abs())).max(0.01);
    let mut link=Link{scale:(276./wide).min(292./(hi[1]-lo[1]).max(0.01)),centre:[(lo[0]+hi[0])*0.5,(lo[1]+hi[1])*0.5],sideways,pieces:vec![],offsets:vec![]};
    let axis=if sideways{2}else{0};
    let mut views:[Lines;2]=Default::default();
    let centres:Vec<V3>=group.iter().map(|g|mul(g.1.iter().fold([0.;3],|a,&i|add(a,parts[i].0.center)),1./g.1.len() as f32)).collect();
    for (k,(bone,main,riders)) in group.iter().enumerate(){
        let mut rest:[Vec<P2>;2]=Default::default();
        let mut lines=[None;2];
        for view in 0..2{
            let polys:Vec<_>=main.iter().map(|&i|outline(&parts[i].0,if view==0{[0,1]}else{[2,1]})).collect();
            let mut l:Vec<P2>=union(&polys).into_iter().map(|p|link.sheet(view,p)).collect();
            l.push(l[0]);
            lines[view]=Some(views[view].len());
            views[view].push(l.clone());
            rest[view]=l;
        }
        let c=centres[k];
        let mut mirror=c;mirror[axis]=-c[axis];
        let twin=if c[axis].abs()<0.02{None}else{
            (0..group.len()).filter(|&j|j!=k&&group[j].1.len()==main.len())
                .map(|j|(j,len(sub(centres[j],mirror)))).filter(|v|v.1<0.05*wide)
                .min_by(|a,b|a.1.total_cmp(&b.1)).map(|v|v.0)
        };
        link.pieces.push(Piece{bone:*bone,parts:main.iter().chain(riders).copied().collect(),lines,rest,twin,
            far:sideways&&twin.is_some()&&c[2]>0.02,riders:riders.len()});
    }
    // Eyes and mouth become plain lines of the front view.
    views[0].extend(face_ink(o).into_iter().map(|l|l.into_iter().map(|p|link.sheet(0,p)).collect::<Vec<_>>()));
    Some((views,link))
}

/// The drawings made on a model on the sheet, as paint on its volumes.
pub fn marks_as_paint(o:&Object3D,link:&Link)->crate::paint::Paint{
    let Some(t)=o.template() else{return Default::default()};
    let parts=o.parts(t);
    let strokes=o.marks.iter().filter_map(|m|{
        let (p,false)=parts.get(m.part)? else{return None};
        let piece=link.pieces.iter().position(|k|k.parts.contains(&m.part))? as u32;
        let on=mm(&p.rot,&diag(p.radii));
        Some(crate::paint::PaintStroke{brush:0,color:m.color,size:m.width,free:false,from:0.,total:0.,
            pts:m.pts.iter().map(|q|crate::paint::Dab::new(add(p.center,mv(&on,*q)),piece)).collect()})
    }).collect();
    crate::paint::Paint{strokes,..Default::default()}
}

/// Moves a point the way an outline was retouched (mean value coordinates: exact for
/// a move or a change of size, smooth when one side of the outline was pushed).
struct Warp{from:Vec<[f64;2]>,shift:Vec<[f64;2]>,limit:f64}
impl Warp{
    fn new(from:&[P2],to:&[P2])->Option<Self>{
        if from.len()!=to.len()||from.len()<4{return None}
        let n=from.len()-1;
        let shift:Vec<[f64;2]>=(0..n).map(|i|[0,1].map(|k|(to[i][k]-from[i][k]) as f64)).collect();
        let limit=shift.iter().map(|s|s[0].hypot(s[1])).fold(0.,f64::max);
        (limit>0.02).then(||Self{from:from[..n].iter().map(|p|p.map(|v|v as f64)).collect(),shift,limit})
    }
    fn apply(&self,p:P2)->P2{
        let q=p.map(|v|v as f64);
        let n=self.from.len();
        let s:Vec<[f64;2]>=self.from.iter().map(|v|[v[0]-q[0],v[1]-q[1]]).collect();
        let r:Vec<f64>=s.iter().map(|v|v[0].hypot(v[1])).collect();
        let out=|d:[f64;2]|[(q[0]+d[0]) as f32,(q[1]+d[1]) as f32];
        let (mut sum,mut d)=(0.,[0.;2]);
        for i in 0..n{
            if r[i]<1e-5{return out(self.shift[i])}
            let j=(i+1)%n;let h=(i+n-1)%n;
            let area=|a:usize,b:usize|s[a][0]*s[b][1]-s[a][1]*s[b][0];
            let dots=|a:usize,b:usize|s[a][0]*s[b][0]+s[a][1]*s[b][1];
            let (a0,a1)=(area(h,i),area(i,j));
            if a1.abs()<1e-7&&dots(i,j)<0.{
                let f=r[i]/(r[i]+r[j]);
                return out([0,1].map(|k|self.shift[i][k]*(1.-f)+self.shift[j][k]*f))
            }
            let mut w=0.;
            if a0.abs()>1e-9{w+=(r[h]-dots(h,i)/r[i])/a0;}
            if a1.abs()>1e-9{w+=(r[j]-dots(i,j)/r[i])/a1;}
            sum+=w;
            for k in 0..2{d[k]+=w*self.shift[i][k];}
        }
        if sum.abs()<1e-9{return p}
        d=d.map(|v|v/sum);
        let l=d[0].hypot(d[1]);
        if l>self.limit*1.4{d=d.map(|v|v*self.limit*1.4/l);}
        out(d)
    }
}

fn ellipsoid(p:&PartDef,rows:usize,cols:usize)->(Vec<V3>,Vec<[u32;3]>){
    let m=mm(&p.rot,&diag(p.radii));
    let place=|e:V3|add(p.center,mv(&m,e));
    let rings:Vec<Vec<V3>>=(1..rows).map(|i|{
        let a=std::f32::consts::PI*i as f32/rows as f32;
        (0..cols).map(|k|{let b=TAU*k as f32/cols as f32;place([a.sin()*b.cos(),a.cos(),a.sin()*b.sin()])}).collect()
    }).collect();
    solid::rings(&rings,[place([0.,1.,0.]),place([0.,-1.,0.])])
}
type Block=(Vec<V3>,Vec<[u32;3]>,Vec<Vec<V3>>);
/// A block, with its twelve edges.
fn block(p:&PartDef)->Block{
    let m=mm(&p.rot,&diag(p.radii));
    let place=|e:V3|add(p.center,mv(&m,e));
    const N:usize=8;
    let f=|i:usize|i as f32*2./N as f32-1.;
    let (mut v,mut t,mut edges)=(vec![],vec![],vec![]);
    for axis in 0..3{
        for s in [-1.,1.]{
            let base=v.len() as u32;
            for i in 0..=N{for j in 0..=N{
                let mut e=[s;3];e[(axis+1)%3]=f(i);e[(axis+2)%3]=f(j);
                v.push(place(e));
            }}
            let w=N as u32+1;
            for i in 0..N as u32{for j in 0..N as u32{
                let [a,b,c,d]=[i*w+j,(i+1)*w+j,(i+1)*w+j+1,i*w+j+1].map(|k|k+base);
                if s>0.{t.push([a,b,c]);t.push([a,c,d]);}else{t.push([a,c,b]);t.push([a,d,c]);}
            }}
            for r in [-1.,1.]{edges.push((0..=N*4).map(|i|{
                let mut e=[s;3];e[(axis+1)%3]=r;e[(axis+2)%3]=i as f32*0.5/N as f32-1.;place(e)
            }).collect());}
        }
    }
    (v,t,edges)
}

/// The retouches of one piece, applied to points of the original model.
struct Bend<'a>{link:&'a Link,front:Option<Warp>,side:Option<Warp>,strength:f32}
impl<'a> Bend<'a>{
    fn new(link:&'a Link,piece:&Piece,views:[Option<&Vec<P2>>;2],strength:f32)->Self{
        let warp=|v:usize|views[v].and_then(|l|Warp::new(&piece.rest[v],l));
        Self{link,front:warp(0),side:warp(1),strength}
    }
    fn apply(&self,mut p:V3)->V3{
        if let Some(a)=&self.front{
            let q=self.link.model(0,a.apply(self.link.sheet(0,[p[0],p[1]])));
            p[0]=q[0];p[1]=q[1];
        }
        if let Some(b)=&self.side{
            let q=self.link.model(1,b.apply(self.link.sheet(1,[p[2],p[1]])));
            p[2]+=(q[0]-p[2])*self.strength;p[1]+=(q[1]-p[1])*self.strength;
        }
        p
    }
}

/// Joints and bone ends of a model as its two drawings stand, in model units.
pub fn skeleton(o:&Object3D,link:&Link,views:&[Lines;2])->Option<(Vec<V3>,Vec<V3>)>{
    let t=o.template()?;
    let parts=o.parts(t);
    let mut joints:Vec<V3>=t.bones.iter().map(|b|b.pivot).collect();
    let mut sums=vec![([0.;3],0.);joints.len()];
    let mut placed=vec![false;joints.len()];
    for piece in &link.pieces{
        let line=|v:usize|piece.lines[v].and_then(|i|views[v].get(i));
        let bend=Bend::new(link,piece,[line(0),line(1)],1.);
        let b=piece.bone.min(joints.len()-1);
        if !placed[b]{placed[b]=true;joints[b]=bend.apply(joints[b]);}
        for &i in &piece.parts{
            if let Some((p,false))=parts.get(i){sums[b].0=add(sums[b].0,bend.apply(p.center));sums[b].1+=1.;}
        }
    }
    for (b,j) in joints.iter_mut().enumerate(){*j=add(*j,link.offset(b));}
    let tips=joints.iter().zip(&sums).map(|(j,(s,n))|if *n>0.{add(*j,mul(sub(mul(*s,1./n),*j),1.58))}else{*j}).collect();
    Some((joints,tips))
}

/// Rebuilds the volumes of a transferred model from its drawings as they are now.
pub fn build(o:&Object3D,link:&Link)->Option<Solid>{
    let t=o.template()?;
    let all=o.parts(t);
    let strength=o.profile_strength.unwrap_or(1.).clamp(0.,1.);
    let sheet:Vec<Vec<P2>>=o.ink.iter().map(|l|l.iter().map(|p|link.sheet(0,*p)).collect()).collect();
    let mut parts:Vec<Part>=vec![];
    let mut pivots:Vec<V3>=t.bones.iter().map(|b|b.pivot).collect();
    let mut placed=vec![false;pivots.len()];
    let mut hosts:Vec<(Vec<P2>,usize,f32)>=vec![];
    let mut drawn=vec![false;o.ink.len()];
    let half=o.ink.iter().flatten().fold([f32::MAX,f32::MIN],|b,p|[b[0].min(p[1]),b[1].max(p[1])]);
    let unit=(half[1]-half[0]).max(0.01);
    let gain=|y:f32|{
        let u=(((half[1]-y)/unit-0.16)*3.).clamp(0.,2.);
        let j=(u as usize).min(1);
        1.+o.depth_zones[j]*(1.-u+j as f32)+o.depth_zones[j+1]*(u-j as f32)
    };
    // Paired limbs keep their own outline in front of the body.
    let limb=|b:usize|{
        let mut own=link.pieces.iter().filter(|p|p.bone==b).peekable();
        own.peek().is_some()&&own.all(|p|p.twin.is_some())
    };
    let family=|piece:&Piece,k:usize|{
        if piece.twin.is_none(){return 1}
        if !limb(piece.bone){return 1000+k as u16}
        let mut b=piece.bone;
        while let Some(p)=t.bones.get(b).and_then(|b|b.parent).filter(|&p|limb(p)){b=p;}
        2000+b as u16
    };
    for (k,piece) in link.pieces.iter().enumerate(){
        let Some(front)=piece.lines[0].filter(|&i|i<o.ink.len()) else{continue};
        drawn[front]=true;
        let shape=Bend::new(link,piece,[Some(&sheet[front]),piece.lines[1].and_then(|i|o.profile.get(i))],strength);
        let bend=|p:V3|->V3{
            let mut p=shape.apply(p);
            p[2]*=gain(p[1]);
            p
        };
        let bone=piece.bone.min(pivots.len()-1);
        if !placed[bone]{
            placed[bone]=true;
            pivots[bone]=add(shape.apply(pivots[bone]),link.offset(bone));
            pivots[bone][2]*=gain(pivots[bone][1]);
        }
        let mut z=(0.,0.);
        for (n,&i) in piece.parts.iter().enumerate(){
            let own=n+piece.riders>=piece.parts.len();
            let Some((p,false))=all.get(i) else{continue};
            let size=p.radii.iter().copied().fold(0.,f32::max)*link.scale;
            let (verts,tris,creases)=if p.prim==Prim::Box{block(p)}else{
                let (v,t)=if size<9.{ellipsoid(p,8,10)}else{ellipsoid(p,20,28)};(v,t,vec![])
            };
            let verts:Vec<V3>=verts.into_iter().map(bend).collect();
            let creases=creases.into_iter().map(|l|l.into_iter().map(bend).collect()).collect();
            let c=bend(p.center);
            z.0+=c[2];z.1+=1.;
            parts.push(Part{verts,tris,creases,piece:k as u32,mask:Default::default(),bone:Some(bone),label:if own||p.prim==Prim::Box{parts.len() as u16+2}else{family(piece,k)},dark:false,axis:vec![c]});
        }
        hosts.push((o.ink[front].clone(),bone,z.0/f32::max(z.1,1.)));
    }
    for (b,p) in pivots.iter_mut().enumerate(){if !placed[b]{*p=add(*p,link.offset(b));}}
    // New closed shapes: an extra volume on the piece they touch.
    let used:Vec<usize>=link.pieces.iter().filter_map(|p|p.lines[1]).collect();
    let side:Vec<Vec<P2>>=o.profile.iter().enumerate().filter(|(i,_)|!used.contains(i))
        .map(|(_,l)|l.iter().map(|p|link.model(1,*p)).collect()).collect();
    for (i,l) in o.ink.iter().enumerate(){
        if drawn[i]{continue}
        let near=|h:&Vec<P2>|l.iter().step_by(3).flat_map(|p|h.iter().step_by(2).map(|q|dist(*p,*q))).fold(f32::MAX,f32::min);
        let within=|h:&Vec<P2>|l.iter().filter(|p|contains(h,**p)).count() as f32/l.len().max(1) as f32;
        if hosts.iter().any(|h|within(&h.0)>0.8){continue}
        let score=|h:&Vec<P2>|within(h)-near(h)/unit;
        let host=hosts.iter().max_by(|a,b|score(&a.0).total_cmp(&score(&b.0)));
        let (bone,z)=host.map_or((0,0.),|h|(h.1,h.2));
        let Some((verts,tris,axis))=solid::volume(l,&side,z,unit,o.roundness,strength) else{continue};
        drawn[i]=true;
        let label=parts.len() as u16+2;
        parts.push(Part{piece:crate::paint::LINE+i as u32,verts,tris,creases:vec![],mask:Default::default(),bone:Some(bone),label,dark:false,axis});
    }
    if parts.is_empty(){return None}
    // The remaining lines are laid on the surface (on both flanks of an animal).
    let extent=parts.iter().flat_map(|p|&p.verts).map(|p|p[0].abs().max(p[1].abs())).fold(0.1,f32::max)*2.04;
    let mut details=vec![];
    for sign in if link.sideways{vec![1.,-1.]}else{vec![1.]}{
        let mut paper=Raster::new([-extent*0.5;2],extent,700);
        for (k,p) in parts.iter().enumerate(){for t in &p.tris{
            paper.tri(t.map(|i|{let v=p.verts[i as usize];[v[0],v[1],v[2]*sign]}),k as u32+1);
        }}
        for (i,l) in o.ink.iter().enumerate(){
            if drawn[i]||l.len()<2{continue}
            let mut line=vec![];
            for w in l.windows(2){
                let n=((dist(w[0],w[1])/(0.006*unit)).ceil() as usize).clamp(1,60);
                for j in 0..n{let f=j as f32/n as f32;line.push([0,1].map(|k|w[0][k]+(w[1][k]-w[0][k])*f));}
            }
            line.push(l[l.len()-1]);
            let line:Vec<_>=line.into_iter().map(|p|{
                let (z,id)=paper.look(p);
                ([p[0],p[1],if id>0{z*sign}else{0.}],(id>0).then(||id as usize-1))
            }).collect();
            if sign>0.||line.iter().all(|p|p.1.is_some()){details.push(line);}
        }
    }
    // Where each joint's handle ends: beyond the middle of what it carries.
    let ends=(0..pivots.len()).map(|i|{
        let own:Vec<V3>=parts.iter().filter(|p|p.bone==Some(i)).flat_map(|p|p.axis.iter().copied()).collect();
        let c=if own.is_empty(){t.bones.iter().position(|b|b.parent==Some(i)).map_or(pivots[i],|k|pivots[k])}
            else{mul(own.iter().fold([0.;3],|a,b|add(a,*b)),1./own.len() as f32)};
        add(pivots[i],mul(sub(c,pivots[i]),1.58))
    }).collect();
    let b=parts.iter().flat_map(|p|&p.verts).fold([f32::MAX,f32::MIN,0.],|b,p|[b[0].min(p[0]),b[1].max(p[0]),b[2].max(p[2].abs()*2.)]);
    let unit=unit.max((b[1]-b[0])*0.6).max(b[2]*0.6);
    Some(Solid{parts,details,pivots,ends:Some(ends),unit:unit/7.65,jump:0.16,tips:vec![],extra:vec![],arms:false,base:0,seats:vec![],fold:false})
}

/// Every model of the library: drawn, rebuilt, and compared with the original.
#[test]
fn library_models_survive_the_transfer(){
    let cam=Camera::default();
    let list=shelf();
    assert!(list.len()>=11);
    let mut sheet=image::RgbaImage::new(1600,list.len() as u32*270);
    for (row,t) in list.iter().enumerate(){
        let mut base=Object3D::new(t,[480.,270.],[40,43,56,255]);
        base.width=2.;
        let (views,link)=draw(&base).unwrap();
        println!("{}: {} pieces, {} lines",t.name,link.pieces.len(),views[0].len());
        let mut o=base.clone();
        o.link=Some(link.clone());
        o.ink=views[0].iter().map(|l|l.iter().map(|p|link.model(0,*p)).collect()).collect();
        o.profile=views[1].clone();
        let mut put=|strokes:Vec<crate::model::Stroke>,x:i64|{
            let d=crate::model::Drawing{strokes,objects:vec![]};
            let tile=crate::export::render_image(&d,&cam,800);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,200,90,400,270).to_image(),x*400,row as i64*270);
        };
        for (v,view) in views.iter().enumerate(){
            put(view.iter().map(|l|crate::model::Stroke{pts:l.iter().map(|p|[p[0]*0.95+337.,p[1]*0.95+118.]).collect(),color:[40,43,56,255],width:1.6}).collect(),v as i64);
        }
        let turned=|o:&Object3D|{let mut o=o.clone();o.size*=1.1;o.rot=[-0.6,0.15,0.];strokes(&[o],&cam)};
        let (a,b)=(turned(&base),turned(&o));
        put(a.to_vec(),2);put(b.to_vec(),3);
        let size=|s:&[crate::model::Stroke]|bbox(&s.iter().flat_map(|s|s.pts.iter().copied()).collect::<Vec<_>>());
        let (a,b)=(size(&a),size(&b));
        for k in 0..4{assert!((a[k]-b[k]).abs()<5.,"{}: {a:?} {b:?}",t.name);}
        // A retouched outline changes its own volume and no other.
        let before=build(&o,&link).unwrap();
        let line=link.pieces[0].lines[0].unwrap();
        for p in &mut o.ink[line]{p[0]*=1.3;}
        let after=build(&o,&link).unwrap();
        assert!(before.parts[0].verts!=after.parts[0].verts);
        if link.pieces.len()>1{assert!(before.parts.last().unwrap().verts==after.parts.last().unwrap().verts);}
        // Taking a piece out clears it from both views and keeps the numbering.
        let (mut v,mut l)=(views.clone(),Some(link.clone()));
        take_out(&mut v,&mut l,0,line);
        assert_eq!(v[1].len(),views[1].len()-1);
        if let Some(l)=l{for p in &l.pieces{for k in 0..2{assert_eq!(v[k][p.lines[k].unwrap()],p.rest[k]);}}}
        let saved:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert_eq!(saved.link.unwrap().pieces.len(),link.pieces.len());
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/transfer.png").unwrap();
}

/// Every animal of the library shows a complete skeleton that can be adjusted.
#[test]
fn animals_have_an_adjustable_skeleton(){
    // The models must stay the same from one volume to the next.
    let _shelf=crate::library::SHELF.lock().unwrap_or_else(|e|e.into_inner());
    let cam=Camera::default();
    let animals:Vec<_>=shelf().into_iter().filter(|t|t.category=="Dinosaures").collect();
    assert!(animals.len()>=5);
    for t in animals{
        let mut o=Object3D::new(t,[480.,270.],[0,0,0,255]);
        let (views,mut link)=draw(&o).unwrap();
        let (joints,tips)=skeleton(&o,&link,&views).unwrap();
        let lines=link.bone_lines(t,&joints,&tips);
        for b in 1..t.bones.len(){assert!(lines.iter().any(|l|l.0==b),"{}: {}",t.name,t.bones[b].name);}
        for l in &lines{assert!(len(sub(l.1,l.2)).is_finite());}
        // Each leg knows the one across, and moving a joint moves the bend of that limb only.
        let leg=(1..t.bones.len()).find(|&b|link.twin_bone(b).is_some()).unwrap();
        let other=link.twin_bone(leg).unwrap();
        assert_eq!(link.twin_bone(other),Some(leg));
        assert!(link.far_bone(leg)!=link.far_bone(other));
        o.ink=views[0].iter().map(|l|l.iter().map(|p|link.model(0,*p)).collect()).collect();
        o.profile=views[1].clone();
        o.link=Some(link.clone());
        let before=build(&o,&link).unwrap();
        for (a,b) in before.pivots.iter().zip(&joints){assert!(len(sub(*a,*b))<1e-3);}
        link.shift_joint(leg,[0.1,0.05,0.]);
        o.link=Some(link.clone());
        let after=build(&o,&link).unwrap();
        for b in 0..t.bones.len(){
            let d=len(sub(after.pivots[b],before.pivots[b]));
            assert!(if b==leg{(d-0.1118).abs()<1e-3}else{d<1e-5});
        }
        assert!(before.parts[0].verts==after.parts[0].verts);
        o.set_joint(leg,[0.,0.,0.5]);
        assert!(!o.skeleton_lines(&cam).is_empty());
    }
}
