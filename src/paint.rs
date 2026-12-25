// Colours laid on the volumes of the object workshop. A brush stroke is kept as
// points on the model at rest; it is spread into fine parallel hairs that lie on the
// surface, so it turns, bends and hides with the volume. Everything comes out as plain
// strokes, like the rest of the drawing: pictures, GIF and video need nothing more.
use crate::model::Stroke;
use crate::obj3d::*;
use crate::solid::{Raster,P2,bbox,contains,dist};
use crate::texture::Texture;
use serde::{Deserialize,Deserializer,Serialize,Serializer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash,Hasher};
use std::rc::Rc;

pub const BRUSHES:[(&str,&str);6]=[
    ("Feutre","Couleur unie et couvrante"),
    ("Pinceau","Trait qui s’affine, avec la trace des poils"),
    ("Crayon","Crayon de couleur, avec du grain"),
    ("Aquarelle","Couleur transparente, qui se superpose"),
    ("Aérographe","Nuage de points, pour les ombres et les taches"),
    ("Poils","Petites mèches, pour la fourrure et les plumes"),
];
pub const FILL:u8=6;
pub const ERASE:u8=7;
/// Pieces known by a line of the front view start here; below are linked pieces.
pub const LINE:u32=1000;

/// A point of a brush stroke, and the piece of the model it lies on.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Dab{pub p:V3,pub piece:u32}
impl Dab{
    pub fn new(p:V3,piece:u32)->Self{Self{p:p.map(|v|(v*2000.).round()/2000.),piece}}
}
fn write_dabs<S:Serializer>(v:&[Dab],s:S)->Result<S::Ok,S::Error>{
    s.collect_seq(v.iter().flat_map(|d|{
        let [x,y,z]=d.p.map(|v|(v*2000.).round() as i32);
        [x,y,z,d.piece as i32]
    }))
}
fn read_dabs<'a,D:Deserializer<'a>>(d:D)->Result<Vec<Dab>,D::Error>{
    let v=Vec::<i32>::deserialize(d)?;
    Ok(v.chunks_exact(4).map(|c|Dab{p:[c[0],c[1],c[2]].map(|v|v as f32/2000.),piece:c[3].max(0) as u32}).collect())
}
fn zero(v:&f32)->bool{*v==0.}

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct PaintStroke{
    pub brush:u8,
    pub color:[u8;4],
    /// Width of the brush in model units.
    pub size:f32,
    /// Paints everything under the brush instead of the shape it is on.
    #[serde(default)]
    pub free:bool,
    /// What the eraser left: where this part began on the whole stroke, and its length.
    #[serde(default,skip_serializing_if="zero")]
    pub from:f32,
    #[serde(default,skip_serializing_if="zero")]
    pub total:f32,
    #[serde(serialize_with="write_dabs",deserialize_with="read_dabs")]
    pub pts:Vec<Dab>,
}
impl PaintStroke{
    fn along(&self)->Vec<f32>{
        let mut d=self.from;
        self.pts.iter().enumerate().map(|(i,p)|{if i>0{d+=len(sub(p.p,self.pts[i-1].p));}d}).collect()
    }
}
/// One shape in a flat colour, or only a closed detail drawn on it (eye, beak...).
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Fill{
    pub color:[u8;4],
    pub piece:u32,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub line:Option<u32>,
    /// Pattern laid instead of the colour, which is then its general tone.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub texture:Option<u16>,
}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq)]
pub struct Paint{
    #[serde(default)]
    pub fills:Vec<Fill>,
    #[serde(default)]
    pub strokes:Vec<PaintStroke>,
    /// Patterns taken from pictures.
    #[serde(default,skip_serializing_if="Vec::is_empty",deserialize_with="read_textures")]
    pub textures:Vec<Texture>,
}
fn read_textures<'a,D:Deserializer<'a>>(d:D)->Result<Vec<Texture>,D::Error>{
    let v=Vec::<Texture>::deserialize(d)?;
    if v.iter().all(Texture::valid){Ok(v)}else{Err(serde::de::Error::custom("texture incomplète"))}
}
impl Paint{
    /// Nothing is painted (patterns may be waiting to be used).
    pub fn is_empty(&self)->bool{self.fills.is_empty()&&self.strokes.is_empty()}
    pub fn is_blank(&self)->bool{self.is_empty()&&self.textures.is_empty()}
    /// Takes the paint off, and keeps the patterns.
    pub fn wash(&mut self){self.fills.clear();self.strokes.clear();}
    pub fn drop_texture(&mut self,i:usize){
        if i>=self.textures.len(){return}
        self.textures.remove(i);
        let i=i as u16;
        self.fills.retain_mut(|f|match f.texture{
            Some(t) if t==i=>false,
            Some(t) if t>i=>{f.texture=Some(t-1);true}
            _=>true
        });
    }
    pub fn clear(&mut self){*self=Self::default();}
    /// Gives a shape its colour, or takes it back.
    pub fn fill(&mut self,piece:u32,line:Option<u32>,color:Option<[u8;4]>,texture:Option<u16>)->bool{
        let same=|f:&Fill|f.line==line&&(line.is_some()||f.piece==piece);
        let old=self.fills.iter().find(|f|same(f)).map(|f|(f.color,f.texture));
        if old==color.map(|c|(c,texture)){return false}
        self.fills.retain(|f|!same(f));
        if let Some(color)=color{self.fills.push(Fill{color,piece,line,texture});}
        true
    }
    pub fn each(&mut self,mut f:impl FnMut(&mut Dab)){
        for d in self.strokes.iter_mut().flat_map(|s|&mut s.pts){f(d);*d=Dab::new(d.p,d.piece);}
    }
    fn drop(&mut self,gone:u32,last:u32){
        let next=|p:u32|if p==gone{None}else{Some(if p>gone&&p<last{p-1}else{p})};
        self.fills.retain_mut(|f|next(f.piece).map(|p|f.piece=p).is_some());
        for s in &mut self.strokes{s.pts.retain_mut(|d|next(d.piece).map(|p|d.piece=p).is_some());}
        self.strokes.retain(|s|!s.pts.is_empty());
    }
    /// A linked piece was removed: its colours go with it.
    pub fn drop_piece(&mut self,k:usize){self.drop(k as u32,LINE);}
    /// A line of the front view was removed.
    pub fn drop_line(&mut self,i:usize){
        self.drop(LINE+i as u32,crate::mouth::INSIDE);
        let i=i as u32;
        self.fills.retain_mut(|f|match f.line{
            Some(l) if l==i=>false,
            Some(l) if l>i=>{f.line=Some(l-1);true}
            _=>true
        });
    }
    /// A line of a part drawn apart was removed, or the whole part.
    pub fn drop_part(&mut self,part:usize,line:Option<usize>){
        use crate::solid::pieces::piece;
        let (from,to)=(piece(part,0),piece(part+1,0));
        if let Some(i)=line{return self.drop(piece(part,i),to)}
        self.fills.retain(|f|!(from..to).contains(&f.piece));
        for s in &mut self.strokes{s.pts.retain(|d|!(from..to).contains(&d.piece));}
        self.strokes.retain(|s|!s.pts.is_empty());
    }
    /// Rubs brush strokes out around a point of the surface.
    pub fn erase(&mut self,p:V3,radius:f32)->bool{
        let mut changed=false;
        let mut out=Vec::with_capacity(self.strokes.len());
        for s in self.strokes.drain(..){
            let r=radius+s.size*0.2;
            if !s.pts.iter().any(|d|len(sub(d.p,p))<r){out.push(s);continue}
            changed=true;
            let along=s.along();
            let total=if s.total>0.{s.total}else{*along.last().unwrap()};
            let mut i=0;
            while i<s.pts.len(){
                if len(sub(s.pts[i].p,p))<r{i+=1;continue}
                let a=i;
                while i<s.pts.len()&&len(sub(s.pts[i].p,p))>=r{i+=1;}
                if i-a>1{out.push(PaintStroke{from:along[a],total,pts:s.pts[a..i].to_vec(),..s.clone()});}
            }
        }
        self.strokes=out;
        changed
    }
}

/// The surface of a model at rest.
pub struct Mesh{
    key:u64,
    verts:Vec<V3>,
    tris:Vec<[u32;3]>,
    normal:Vec<V3>,
    /// Direction of the surface at each point, smoothed.
    soft:Vec<V3>,
    /// Volume of each triangle, then the piece and the group of each volume. Volumes of
    /// one group have no line between them.
    of:Vec<u32>,
    piece:Vec<u32>,
    group:Vec<u32>,
    grid:HashMap<[i32;3],Vec<u32>>,
    cell:f32,
    /// Closed lines drawn on the surface, largest first.
    details:Vec<(u32,Vec<P2>)>,
    sideways:bool,
    relief:bool,
}
/// A point stuck to a triangle.
#[derive(Clone,Copy)]
struct Stuck{tri:u32,w:[f32;3]}

fn closest(p:V3,[a,b,c]:[V3;3])->V3{
    let (ab,ac,ap)=(sub(b,a),sub(c,a),sub(p,a));
    let (d1,d2)=(dot(ab,ap),dot(ac,ap));
    if d1<=0.&&d2<=0.{return a}
    let bp=sub(p,b);let (d3,d4)=(dot(ab,bp),dot(ac,bp));
    if d3>=0.&&d4<=d3{return b}
    let vc=d1*d4-d3*d2;
    if vc<=0.&&d1>=0.&&d3<=0.{return add(a,mul(ab,d1/(d1-d3)))}
    let cp=sub(p,c);let (d5,d6)=(dot(ab,cp),dot(ac,cp));
    if d6>=0.&&d5<=d6{return c}
    let vb=d5*d2-d1*d6;
    if vb<=0.&&d2>=0.&&d6<=0.{return add(a,mul(ac,d2/(d2-d6)))}
    let va=d3*d6-d5*d4;
    if va<=0.&&d4-d3>=0.&&d5-d6>=0.{return add(b,mul(sub(c,b),(d4-d3)/((d4-d3)+(d5-d6))))}
    let k=1./(va+vb+vc);
    add(a,add(mul(ab,vb*k),mul(ac,vc*k)))
}

impl Mesh{
    fn new(key:u64,verts:Vec<V3>,mut tris:Vec<[u32;3]>,of:Vec<u32>,piece:Vec<u32>,group:Vec<u32>)->Self{
        // Outward faces, whichever way each outline was drawn.
        let mut volume=vec![0.;piece.len()];
        let mut middle=vec![([0.;3],0.);piece.len()];
        for (t,&k) in tris.iter().zip(&of){
            let m=&mut middle[k as usize];
            m.0=add(m.0,verts[t[0] as usize]);m.1+=1.;
        }
        for (t,&k) in tris.iter().zip(&of){
            let m=&middle[k as usize];let m=mul(m.0,1./m.1);
            let [a,b,c]=t.map(|i|sub(verts[i as usize],m));
            volume[k as usize]+=dot(a,cross(b,c));
        }
        for (t,&k) in tris.iter_mut().zip(&of){if volume[k as usize]<0.{t.swap(1,2);}}
        let b=verts.iter().fold([f32::MAX,f32::MIN],|b,p|[b[0].min(p[0]).min(p[1]),b[1].max(p[0]).max(p[1])]);
        let cell=((b[1]-b[0])/26.).max(0.01);
        let mut grid:HashMap<[i32;3],Vec<u32>>=HashMap::new();
        let mut normal=Vec::with_capacity(tris.len());
        for (i,t) in tris.iter().enumerate(){
            let [a,b,c]=t.map(|i|verts[i as usize]);
            normal.push(cross(sub(b,a),sub(c,a)));
            let lo=[0,1,2].map(|k|(a[k].min(b[k]).min(c[k])/cell).floor() as i32);
            let hi=[0,1,2].map(|k|(a[k].max(b[k]).max(c[k])/cell).floor() as i32);
            for x in lo[0]..=hi[0]{for y in lo[1]..=hi[1]{for z in lo[2]..=hi[2]{grid.entry([x,y,z]).or_default().push(i as u32);}}}
        }
        let mut soft=vec![[0.;3];verts.len()];
        for (t,n) in tris.iter().zip(&normal){for &i in t{soft[i as usize]=add(soft[i as usize],*n);}}
        for _ in 0..3{
            let old=soft.iter().map(|n|normalize(add(*n,[0.,0.,1e-9]))).collect::<Vec<_>>();
            soft=old.clone();
            for t in &tris{for k in 0..3{soft[t[k] as usize]=add(soft[t[k] as usize],mul(old[t[(k+1)%3] as usize],0.5));}}
        }
        Self{key,verts,soft,tris,normal,of,piece,group,grid,cell,details:vec![],sideways:false,relief:false}
    }
    fn tri(&self,i:u32)->[V3;3]{self.tris[i as usize].map(|v|self.verts[v as usize])}
    fn around(&self,p:V3,r:f32)->Vec<u32>{
        let mut v=vec![];
        let lo=p.map(|v|((v-r)/self.cell).floor() as i32);
        let hi=p.map(|v|((v+r)/self.cell).floor() as i32);
        for x in lo[0]..=hi[0]{for y in lo[1]..=hi[1]{for z in lo[2]..=hi[2]{
            if let Some(l)=self.grid.get(&[x,y,z]){v.extend(l);}
        }}}
        v.sort_unstable();v.dedup();
        v
    }
    fn nearest(&self,p:V3,list:&[u32])->Option<(u32,V3,f32)>{
        list.iter().map(|&i|{let q=closest(p,self.tri(i));(i,q,len(sub(q,p)))}).min_by(|a,b|a.2.total_cmp(&b.2))
    }
    /// Volume whose surface is closest to a point.
    pub fn part_near(&self,p:V3)->Option<usize>{
        (1..7).find_map(|k|self.nearest(p,&self.around(p,self.cell*k as f32*k as f32*0.5))).map(|v|self.of[v.0 as usize] as usize)
    }
    /// Largest dimension of the model.
    pub fn span(&self)->f32{self.cell*26.}
    pub fn part_of(&self,piece:u32)->Option<usize>{self.piece.iter().position(|&p|p==piece)}
    pub fn piece(&self,part:usize)->u32{self.piece[part]}
    /// The volume of a piece closest to a point: a leg drawn once stands on both flanks.
    fn part_at(&self,piece:u32,p:V3)->Option<usize>{
        let mut all=self.piece.iter().enumerate().filter(|(_,&q)|q==piece).map(|v|v.0);
        let first=all.next()?;
        if all.next().is_none(){return Some(first)}
        [1.,3.,8.].iter().find_map(|k|{
            let list:Vec<u32>=self.around(p,self.cell*k).into_iter().filter(|&i|self.piece[self.of[i as usize] as usize]==piece).collect();
            self.nearest(p,&list)
        }).map_or(Some(first),|v|Some(self.of[v.0 as usize] as usize))
    }
    pub fn group(&self,part:usize)->u32{self.group[part]}
    /// Every piece without a line between it and this one.
    pub fn pieces_with(&self,part:usize)->Vec<u32>{
        let mut v:Vec<u32>=(0..self.piece.len()).filter(|&k|self.group[k]==self.group[part]).map(|k|self.piece[k]).collect();
        v.sort_unstable();v.dedup();v
    }
    /// Smallest closed detail around a point of the surface.
    pub fn detail(&self,h:&Hit)->Option<u32>{
        if !self.sideways&&self.normal[h.tri as usize][2]>0.{return None}
        self.detail_at(h.p)
    }
    pub fn detail_at(&self,p:V3)->Option<u32>{
        self.details.iter().rev().find(|(_,l)|contains(l,[p[0],p[1]])).map(|d|d.0)
    }
    /// Lays offsets (along, across) around a point on the surface, straight down onto it.
    fn lay(&self,d:&Dab,free:bool,dir:V3,size:f32,spots:&[P2])->Vec<Option<Stuck>>{
        let part=self.part_at(d.piece,d.p);
        let own=part.map(|k|self.group[k]);
        let mine=|i:u32|own.is_none_or(|g|self.group[self.of[i as usize] as usize]==g);
        let reach=size*0.62+self.cell*0.3;
        let mut all=vec![];let mut close=vec![];
        for k in [1.,2.5,6.]{
            all=self.around(d.p,reach*k+if k>1.{self.cell}else{0.});
            close=all.iter().copied().filter(|&i|mine(i)).collect();
            if !close.is_empty(){break}
        }
        let same:Vec<u32>=close.iter().copied().filter(|&i|self.piece[self.of[i as usize] as usize]==d.piece).collect();
        let Some((first,c,_))=self.nearest(d.p,if same.is_empty(){&close}else{&same}) else{return vec![None;spots.len()]};
        let lead=normalize(self.normal[first as usize]);
        let mut n=mul(lead,1e-4);
        let soft=(size*0.5).max(self.cell*0.3);
        for &i in if same.is_empty(){&close}else{&same}{
            let m=self.normal[i as usize];
            if dot(normalize(m),lead)<0.3{continue}
            let [a,b,e]=self.tri(i);
            let r=len(sub(mul(add(a,add(b,e)),1./3.),c))/soft;
            n=add(n,mul(m,(-r*r).exp()));
        }
        let n=normalize(n);
        let mut u=sub(dir,mul(n,dot(dir,n)));
        if len(u)<1e-4{u=cross(n,if n[1].abs()<0.9{[0.,1.,0.]}else{[1.,0.,0.]});}
        let u=normalize(u);let v=cross(n,u);
        let high=size*0.55+self.cell*0.25;
        // Triangles facing the brush, ready to be crossed by a line along n.
        let flat:Vec<(u32,[P2;3],[f32;3],[f32;4])>=(if free{&all}else{&close}).iter().filter(|&&i|dot(self.normal[i as usize],n)>0.).map(|&i|{
            let t=self.tri(i).map(|p|sub(p,c));
            let q=t.map(|p|[dot(p,u),dot(p,v)]);
            (i,q,t.map(|p|dot(p,n)),bbox(&q))
        }).collect();
        spots.iter().map(|s|{
            let mut best:Option<(f32,Stuck)>=None;
            for (i,q,h,b) in &flat{
                if s[0]<b[0]-1e-4||s[1]<b[1]-1e-4||s[0]>b[2]+1e-4||s[1]>b[3]+1e-4{continue}
                let w=weights(*s,*q);
                if w.iter().any(|w|*w< -1e-3){continue}
                let z=w[0]*h[0]+w[1]*h[1]+w[2]*h[2];
                if z.abs()>high||best.is_some_and(|b|b.0>=z){continue}
                best=Some((z,Stuck{tri:*i,w}));
            }
            best.map(|b|b.1)
        }).collect()
    }
}
fn weights(p:P2,q:[P2;3])->[f32;3]{
    let [a,b,c]=q;
    let det=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]);
    if det.abs()<1e-12{return [-1.;3]}
    let s=((p[0]-a[0])*(c[1]-a[1])-(p[1]-a[1])*(c[0]-a[0]))/det;
    let t=((b[0]-a[0])*(p[1]-a[1])-(b[1]-a[1])*(p[0]-a[0]))/det;
    [1.-s-t,s,t]
}

fn area(l:&[P2])->f32{
    l.iter().zip(l.iter().cycle().skip(1)).map(|(a,b)|a[0]*b[1]-a[1]*b[0]).sum::<f32>().abs()*0.5
}
fn closed(l:&[P2])->bool{
    let b=bbox(l);
    l.len()>3&&dist(l[0],l[l.len()-1])<0.12*((b[2]-b[0])+(b[3]-b[1]))
}

/// The surface of an object, whatever its pose.
fn mesh(o:&Object3D)->Option<Rc<Mesh>>{
    thread_local!{static CACHE:RefCell<HashMap<u64,Option<Rc<Mesh>>>>=RefCell::new(HashMap::new());}
    let key=crate::solid::key(o)?;
    if let Some(m)=CACHE.with(|c|c.borrow().get(&key).cloned()){return m}
    let m=(||{
        let (mut of,mut piece,mut group)=(vec![],vec![],vec![]);
        let mut m=if let Some(s)=crate::solid::build(o){
            let (mut verts,mut tris)=(vec![],vec![]);
            for (k,p) in s.parts.iter().enumerate(){
                let base=verts.len() as u32;
                verts.extend(p.verts.iter().copied());
                tris.extend(p.tris.iter().map(|t|t.map(|i|i+base)));
                of.resize(tris.len(),k as u32);
                piece.push(p.piece);group.push(p.label as u32);
            }
            Mesh::new(key,verts,tris,of,piece,group)
        }else{
            if o.link.is_some()||o.template().is_none(){return None}
            let (verts,list)=crate::ink::relief_mesh(o);
            let tris:Vec<[u32;3]>=list.chunks_exact(3).map(|t|[t[0],t[1],t[2]]).collect();
            // One region per outline that is not inside another one.
            let outer:Vec<usize>=(0..o.ink.len()).filter(|&i|closed(&o.ink[i])&&
                !(0..o.ink.len()).any(|j|j!=i&&closed(&o.ink[j])&&area(&o.ink[j])>area(&o.ink[i])&&o.ink[i].iter().filter(|p|contains(&o.ink[j],**p)).count()*10>o.ink[i].len()*9)).collect();
            piece=outer.iter().map(|&i|LINE+i as u32).collect();
            if piece.is_empty(){piece.push(LINE);}
            group=(0..piece.len() as u32).collect();
            let near=|p:P2,i:usize|o.ink[i].iter().map(|q|dist(p,*q)).fold(f32::MAX,f32::min);
            for t in &tris{
                let p=[verts[t[0] as usize][0],verts[t[0] as usize][1]];
                let k=outer.iter().position(|&i|contains(&o.ink[i],p)).or_else(||
                    (0..outer.len()).min_by(|&a,&b|near(p,outer[a]).total_cmp(&near(p,outer[b])))).unwrap_or(0);
                of.push(k as u32);
            }
            let mut m=Mesh::new(key,verts,tris,of,piece,group);
            m.relief=true;m
        };
        if m.tris.is_empty(){return None}
        m.sideways=o.sideways()&&!m.relief;
        let used=|i:usize|m.piece.contains(&(LINE+i as u32))||o.link.as_ref().is_some_and(|l|l.piece_of(0,i).is_some());
        let ink=if m.sideways{crate::solid::profile::ink(o)}else{o.ink.clone()};
        let mut details:Vec<(u32,Vec<P2>)>=ink.iter().enumerate().filter(|(i,l)|closed(l)&&!used(*i)).map(|(i,l)|(i as u32,l.clone())).collect();
        details.sort_by(|a,b|area(&b.1).total_cmp(&area(&a.1)));
        m.details=details;
        Some(Rc::new(m))
    })();
    CACHE.with(|c|{
        let mut c=c.borrow_mut();
        if c.len()>80{c.clear();}
        c.insert(key,m.clone());
    });
    m
}

/// A point of the model found under the pointer.
#[derive(Clone,Copy,Debug)]
pub struct Hit{pub p:V3,pub part:usize,tri:u32}

/// A model as it stands on the sheet, ready to be painted.
pub struct View{
    pub mesh:Rc<Mesh>,
    screen:Vec<V3>,
    raster:Raster,
    /// Sheet pixels per model unit.
    pub scale:f32,
    eps:f32,
}
const N:usize=800;

pub fn view(o:&Object3D,cam:&Camera)->Option<Rc<View>>{
    thread_local!{static CACHE:RefCell<Vec<(u64,Rc<View>)>>=RefCell::new(vec![]);}
    if o.ink.is_empty(){return None}
    let mut h=std::collections::hash_map::DefaultHasher::new();
    crate::solid::key(o)?.hash(&mut h);
    serde_json::to_vec(&(o.pos,o.depth,o.size,o.rot,o.stretch,&o.joints,o.face.mouth_open,cam)).ok()?.hash(&mut h);
    let key=h.finish();
    if let Some(v)=CACHE.with(|c|c.borrow().iter().find(|v|v.0==key).map(|v|v.1.clone())){return Some(v)}
    let (mesh,screen)=stand(o,cam)?;
    let c=o.global(cam).t;
    let near=cam.scale(c[2]);
    let scale=o.size*(o.stretch[0]*o.stretch[1]).max(0.01).sqrt()*near;
    let v=Rc::new(View::new(mesh,screen,scale));
    CACHE.with(|c|{
        let mut c=c.borrow_mut();
        if c.len()>5{c.remove(0);}
        c.push((key,v.clone()));
    });
    Some(v)
}

/// Every point of the surface on the sheet, with its depth.
pub fn placed(o:&Object3D,cam:&Camera)->Option<Vec<V3>>{Some(stand(o,cam)?.1)}

fn stand(o:&Object3D,cam:&Camera)->Option<(Rc<Mesh>,Vec<V3>)>{
    let mesh=mesh(o)?;
    // Sketches seen straight on are drawn exactly as they were on paper: no perspective
    // on the volume either, so that colours stay inside the lines.
    let plain=mesh.relief&&cam.straight()&&o.rot[0]==0.&&o.rot[1]==0.&&(o.rot[2]==0.&&o.joints.iter().all(|j|*j==[0.;3])
        ||mesh.relief&&o.anatomy.active()&&o.joints.iter().all(|j|j[0]==0.&&j[1]==0.));
    let screen=if plain{crate::ink::paper_pose(o,cam,&mesh.verts)}else if mesh.relief{crate::ink::relief_pose(o,cam,&mesh.verts)}else{crate::solid::build(o)?.pose(o,cam)?};
    Some((mesh,screen))
}

/// The shape of a model on the sheet, as flat bands of one colour.
pub fn silhouette(o:&Object3D,cam:&Camera,color:[u8;4])->Vec<Stroke>{
    const STEP:usize=3;
    let Some(v)=view(o,cam) else{return vec![]};
    let r=&v.raster;
    let mut out=vec![];
    for y in (0..N-STEP).step_by(STEP){
        let row=(y+STEP/2)*N;
        let mut from=None;
        for x in 0..N{
            let hit=r.id[row+x]!=0;
            if hit&&from.is_none(){from=Some(x);}
            if let (false,Some(a))=(hit,from){
                let at=|x:f32,y:f32|[r.lo[0]+x/r.scale,r.lo[1]+y/r.scale];
                // A little overlap, so that no line shows between two bands.
                let (l,h,t,b)=(a as f32-0.5,x as f32-0.5,y as f32-0.8,(y+STEP) as f32+0.3);
                out.push(Stroke{pts:vec![at(l,t),at(h,t),at(h,b),at(l,b)],color,width:0.});
                from=None;
            }
        }
    }
    out
}

impl View{
    fn new(mesh:Rc<Mesh>,screen:Vec<V3>,scale:f32)->Self{
        let b=screen.iter().fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],|b,p|[b[0].min(p[0]),b[1].min(p[1]),b[2].max(p[0]),b[3].max(p[1])]);
        let extent=(b[2]-b[0]).max(b[3]-b[1]).max(1.)*1.03;
        let mut raster=Raster::new([(b[0]+b[2]-extent)*0.5,(b[1]+b[3]-extent)*0.5],extent,N);
        for (i,t) in mesh.tris.iter().enumerate(){raster.tri(t.map(|i|screen[i as usize]),i as u32+1);}
        let eps=mesh.cell*scale*0.16;
        Self{mesh,screen,raster,scale,eps}
    }
    fn at(&self,s:Stuck)->(V3,bool){
        let [a,b,c]=self.mesh.tris[s.tri as usize].map(|i|self.screen[i as usize]);
        let facing=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])>0.;
        (add(mul(a,s.w[0]),add(mul(b,s.w[1]),mul(c,s.w[2]))),facing)
    }
    fn rest(&self,tri:u32,q:P2)->V3{
        let w=weights(q,self.mesh.tris[tri as usize].map(|i|{let p=self.screen[i as usize];[p[0],p[1]]})).map(|w|w.clamp(0.,1.));
        let k=1./(w[0]+w[1]+w[2]).max(1e-6);
        let [a,b,c]=self.mesh.tri(tri);
        mul(add(mul(a,w[0]),add(mul(b,w[1]),mul(c,w[2]))),k)
    }
    pub fn hit(&self,q:P2)->Option<Hit>{
        let (_,id)=self.raster.look(q);
        // The buffer stops at its border: a point far outside touches nothing.
        let r=&self.raster;
        if id==0||[0,1].iter().any(|&k|q[k]<r.lo[k]||q[k]>r.lo[k]+N as f32/r.scale){return None}
        let tri=id-1;
        Some(Hit{p:self.rest(tri,q),part:self.mesh.of[tri as usize] as usize,tri})
    }
    /// Where a place of the front (or of the middle, between both flanks) stands on the sheet.
    pub fn spot(&self,p:P2)->Option<P2>{
        let near=|back:bool|self.mesh.verts.iter().zip(&self.screen).filter(|(v,_)|(v[2]>0.)==back)
            .min_by(|a,b|dist([a.0[0],a.0[1]],p).total_cmp(&dist([b.0[0],b.0[1]],p))).map(|v|[v.1[0],v.1[1]]);
        match (near(false),near(true).filter(|_|self.mesh.sideways)){(Some(a),Some(b))=>Some([(a[0]+b[0])*0.5,(a[1]+b[1])*0.5]),(a,b)=>a.or(b)}
    }
    fn seen(&self,q:V3)->bool{
        let (z,id)=self.raster.look([q[0],q[1]]);
        id==0||q[2]<=z+self.eps
    }
    pub fn render(&self,paint:&Paint)->Vec<Stroke>{self.render_at(paint,190.,1.)}
    /// `grain`: how many squares of a pattern fit across the model. `zoom`: how close it is seen,
    /// for the edges of the fills.
    pub fn render_at(&self,paint:&Paint,grain:f32,zoom:f32)->Vec<Stroke>{
        let mut out=vec![];
        self.fills(paint,grain,zoom.max(1.),&mut out);
        let mut rng=0u32;
        for s in &paint.strokes{
            for h in hairs(&self.mesh,s).iter(){
                rng=rng.wrapping_add(1);
                self.hair(h,rng,&mut out);
            }
        }
        out
    }
    fn hair(&self,h:&Hair,row:u32,out:&mut Vec<Stroke>){
        let width=h.width*self.scale;
        if h.pts.len()==1{
            if let Some((q,true))=h.pts[0].map(|s|self.at(s)){
                if self.seen(q){out.push(Stroke{pts:vec![[q[0],q[1]]],color:h.color,width});}
            }
            return
        }
        let mut line:Vec<(P2,bool)>=vec![];
        let mut last:Option<(V3,bool)>=None;
        let mut d=0.;
        let grain=(h.grain*self.scale).max(3.);
        let mut mark=|q:V3,ok:bool,d:f32|{
            let ok=ok&&(h.grain==0.||smooth(d/grain,row)<0.66)&&self.seen(q);
            line.push(([q[0],q[1]],ok));
        };
        for s in &h.pts{
            let now=s.map(|s|self.at(s));
            match (last,now){
                (Some(a),Some(b))=>{
                    let l=dist([a.0[0],a.0[1]],[b.0[0],b.0[1]]);
                    let n=((l/if h.grain>0.{(grain*0.35).min(3.)}else{3.}).ceil() as usize).clamp(1,40);
                    for k in 1..=n{
                        let f=k as f32/n as f32;
                        mark(lerp(a.0,b.0,f),if f<0.5{a.1}else{b.1},d+l*f);
                    }
                    d+=l;
                }
                (None,Some(b))=>mark(b.0,b.1,d),
                (Some(a),None)=>mark(a.0,false,d),
                _=>{}
            }
            last=now;
        }
        push_runs(out,&line,false,h.color,width);
    }
    /// Flat shapes and lines of the front of the model (or of both flanks), laid on its surface.
    pub fn decal(&self,flats:&[(Vec<P2>,[u8;4])],lines:&[Vec<P2>],ink:[u8;4],width:f32)->[Vec<Stroke>;2]{
        let mut out=[vec![],vec![]];
        let m=&self.mesh;
        let b=flats.iter().map(|f|&f.0).chain(lines).fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],|b,l|{let q=bbox(l);[b[0].min(q[0]),b[1].min(q[1]),b[2].max(q[2]),b[3].max(q[3])]});
        if b[0]>b[2]{return out}
        let near:Vec<(u32,[P2;3],[f32;4],[f32;3])>=(0..m.tris.len() as u32).filter_map(|i|{
            let t=m.tri(i);
            let q=t.map(|p|[p[0],p[1]]);
            let k=bbox(&q);
            // A shut mouth is thinner than what its middle is measured on.
            (k[0]<=b[2]&&k[2]>=b[0]&&k[1]<=b[3]+0.1&&k[3]>=b[1]-0.1).then_some((i,q,k,t.map(|p|p[2])))
        }).collect();
        // A place on one flank.
        let on=|p:P2,side:f32|->Option<(V3,bool)>{
            let mut best:Option<(f32,Stuck)>=None;
            for (i,q,k,z) in &near{
                if p[0]<k[0]||p[0]>k[2]||p[1]<k[1]||p[1]>k[3]{continue}
                let w=weights(p,*q);
                if w.iter().any(|w|*w< -1e-3){continue}
                let z=(w[0]*z[0]+w[1]*z[1]+w[2]*z[2])*side;
                if z<=0.&&m.sideways||best.is_some_and(|b|b.0>=z){continue}
                best=Some((z,Stuck{tri:*i,w}));
            }
            Some(self.at(best?.1))
        };
        // Where a flank ends in front of a place that is beyond the face.
        let edge=|p:P2,side:f32|->Option<V3>{
            if !m.sideways{return None}
            let (mut out,mut hit)=(p,[b[0],p[1]]);
            let mut v=on(hit,side)?;
            for _ in 0..12{
                let mid=[(out[0]+hit[0])*0.5,p[1]];
                if let Some(q)=on(mid,side){hit=mid;v=q;}else{out=mid;}
            }
            Some(v.0)
        };
        // The front of the face, between both flanks, is seen when the far one is ahead of the near one.
        let ahead=|p:P2|->Option<[V3;2]>{Some([edge(p,-1.)?,edge(p,1.)?])};
        let open=|a:[V3;2],up:P2|(a[1][0]-a[0][0])*up[1]-(a[1][1]-a[0][1])*up[0]< -0.3*(up[0].hypot(up[1]));
        let front=m.sideways&&{
            let (y,h)=((b[1]+b[3])*0.5,((b[3]-b[1])*0.2).max(0.05));
            match (ahead([b[2],y]),ahead([b[2],y+h])){(Some(a),Some(c))=>open(a,[c[0][0]-a[0][0],c[0][1]-a[0][1]]),_=>false}
        };
        let lap=(width*0.2).clamp(0.05,0.4);
        let grown=|q:[P2;4]|{
            // A little overlap, so that no line shows between two cells.
            let (a,b)=if dist(q[0],q[1])>dist(q[3],q[2]){(q[0],q[1])}else{(q[3],q[2])};
            let d=dist(a,b).max(1e-3);
            let across=[(b[0]-a[0])/d*lap*0.5,(b[1]-a[1])/d*lap*0.5];
            let side=if (q[3][0]-q[0][0])*-across[1]+(q[3][1]-q[0][1])*across[0]<0.{-2.}else{2.};
            let up=[-across[1]*side,across[0]*side];
            q.iter().zip([[-1.,-1.],[1.,-1.],[1.,1.],[-1.,1.]]).map(|(p,s)|[0,1].map(|k|p[k]+across[k]*s[0]+up[k]*s[1])).collect::<Vec<P2>>()
        };
        for (l,color) in flats{
            let b=bbox(l);
            let tall=(b[3]-b[1])*self.scale;
            let rows=((tall/1.1).ceil() as usize).clamp(6,56);
            let cells=crate::mouth::cells(l,rows);
            for side in if m.sideways{&[-1.,1.][..]}else{&[-1.][..]}{
                let side=*side;
                for c in &cells{
                    let here=c.map(|p|on(p,side));
                    let beyond=here.iter().any(|h|h.is_none());
                    if here.iter().all(|h|h.is_none()){continue}
                    let Some(q)=(0..4).map(|k|here[k].or_else(||edge(c[k],side).map(|v|(v,true)))).collect::<Option<Vec<_>>>() else{continue};
                    if q.iter().filter(|q|q.1).count()>2&&q.iter().all(|q|self.seen(q.0)){
                        let q:Vec<P2>=q.iter().map(|q|[q.0[0],q.0[1]]).collect();
                        if dist(q[0],q[1])+dist(q[2],q[3])>0.02{out[0].push(Stroke{pts:grown([q[0],q[1],q[2],q[3]]),color:*color,width:-1.});}
                    }
                    if !beyond||!front||side>0.{continue}
                    if let (Some(a),Some(d))=(ahead([c[1][0].max(c[2][0]),c[0][1]]),ahead([c[1][0].max(c[2][0]),c[3][1]])){
                        if [a,d].iter().flatten().all(|q|self.seen(*q)){
                            let p=|v:V3|[v[0],v[1]];
                            out[0].push(Stroke{pts:grown([p(a[0]),p(a[1]),p(d[1]),p(d[0])]),color:*color,width:-1.});
                        }
                    }
                }
            }
        }
        for l in lines{
            let n=((l.windows(2).map(|w|dist(w[0],w[1])).sum::<f32>()*self.scale/2.5).ceil() as usize).clamp(12,240);
            let pts=crate::solid::resample(l,n);
            for side in if m.sideways{&[-1.,1.][..]}else{&[-1.][..]}{
                let mut run:Vec<(P2,bool)>=vec![];
                let mut inside=true;
                for p in &pts{
                    if let Some((q,ok))=on(*p,*side){
                        if !inside{run.push(([0.;2],false));}
                        run.push(([q[0],q[1]],ok&&self.seen(q)));inside=true;
                    }else if inside{
                        // As far as the middle of the face, where the other flank takes over.
                        inside=false;
                        if let Some(q)=edge(*p,*side){run.push(([q[0],q[1]],self.seen(q)));}
                        if let Some([a,c])=ahead(*p).filter(|_|front&&*side<0.){
                            if self.seen(a)&&self.seen(c){run.push(([c[0],c[1]],true));}
                        }
                    }
                }
                push_runs(&mut out[1],&run,false,ink,width);
            }
        }
        out
    }
    /// Flat colours, laid as touching horizontal lines.
    fn fills(&self,paint:&Paint,grain:f32,zoom:f32,out:&mut Vec<Stroke>){
        if paint.fills.is_empty(){return}
        let (m,r)=(&self.mesh,&self.raster);
        let base:HashMap<u32,usize>=paint.fills.iter().enumerate().filter(|(_,f)|f.line.is_none()).map(|(i,f)|(f.piece,i)).collect();
        let base:Vec<usize>=m.piece.iter().map(|p|base.get(p).map_or(0,|i|i+1)).collect();
        // Details, largest first, with the triangles they may touch.
        let details:Vec<(usize,&Vec<P2>,[f32;4],Vec<bool>)>=m.details.iter().filter_map(|(l,line)|{
            let i=paint.fills.iter().position(|f|f.line==Some(*l))?;
            let own:Vec<u32>=m.piece.iter().zip(&m.group).filter(|(p,_)|**p==paint.fills[i].piece).map(|v|*v.1).collect();
            if own.is_empty(){return None}
            let b=bbox(line);
            let near=(0..m.tris.len()).map(|t|{
                if !own.contains(&m.group[m.of[t] as usize])||!m.sideways&&m.normal[t][2]>0.{return false}
                let q=bbox(&m.tri(t as u32).map(|p|[p[0],p[1]]));
                q[0]<=b[2]&&q[2]>=b[0]&&q[1]<=b[3]&&q[3]>=b[1]
            }).collect();
            Some((i+1,line,b,near))
        }).collect();
        let cell=1./r.scale;
        let step=((0.9/zoom/cell).ceil() as usize).max(if zoom>1.5{1}else{2});
        // Rows overlap by a full pixel (no stripes) and stop short of the outline above
        // and below by what they stick out.
        let width=step as f32*cell*1.15+1.1/zoom;
        let margin=((width*0.5-0.9/zoom)/cell).round().max(0.) as usize;
        // What a pixel is painted with: a detail, or else the shape it is on.
        let code=|x:usize,y:usize,id:u32|->usize{
            let t=id as usize-1;
            let mut c=base[m.of[t] as usize];
            let mut rest=None;
            for (i,line,b,near) in &details{
                if !near[t]{continue}
                let p=*rest.get_or_insert_with(||self.rest(id-1,[r.lo[0]+x as f32*cell,r.lo[1]+y as f32*cell]));
                if p[0]>=b[0]&&p[0]<=b[2]&&p[1]>=b[1]&&p[1]<=b[3]&&contains(line,[p[0],p[1]]){c=*i;}
            }
            c
        };
        for y in (step/2..N).step_by(step){
            let sy=r.lo[1]+y as f32*cell;
            let mut from=0;let mut now=0;
            for x in 0..=N{
                let mut id=if x<N{r.id[y*N+x]}else{0};
                if id>0&&(y<margin||y+margin>=N||r.id[(y-margin)*N+x]==0||r.id[(y+margin)*N+x]==0){id=0;}
                let c=if id>0{code(x,y,id)}else{0};
                let differs=match (now,c){(0,0)=>false,(0,_)|(_,0)=>true,(a,b)=>paint.fills[a-1].color!=paint.fills[b-1].color};
                if !differs{continue}
                if now>0{
                    let (a,b)=(r.lo[0]+from as f32*cell,r.lo[0]+(x as f32-1.)*cell);
                    let inset=(width*0.4).min((b-a)*0.5);
                    let color=paint.fills[now-1].color;
                    let pts=if b-a>width*0.6{vec![[a+inset,sy],[b-inset,sy]]}else{vec![[(a+b)*0.5,sy]]};
                    let width=if pts.len()==1{(b-a).max(cell)}else{width};
                    // No crumbs of the mouth between two teeth.
                    let crumb=b-a<1.2&&(crate::mouth::INSIDE..crate::solid::pieces::PART).contains(&paint.fills[now-1].piece);
                    if !crumb{out.push(Stroke{pts,color,width});}
                }
                from=x;now=c;
            }
        }
        // Patterns over their general tone, as small squares in the colours of the picture.
        if paint.fills.iter().all(|f|f.texture.is_none()){return}
        let least=if grain>200.{0f32}else{1.4};
        let block=((least.max(N as f32*cell/grain)/cell).round() as usize).max(2);
        let wide=block as f32*cell/self.scale;
        for y in (0..N-block).step_by(block){
            let mut run:Option<(usize,[u8;4])>=None;
            for x in (0..N).step_by(block){
                let (cx,cy)=(x+block/2,y+block/2);
                let id=if cx<N{r.id[cy*N+cx]}else{0};
                let ink=(id>0).then(||code(cx,cy,id)).filter(|&c|c>0)
                    .and_then(|c|paint.textures.get(paint.fills[c-1].texture? as usize)).map(|t|{
                        let p=self.rest(id-1,[r.lo[0]+cx as f32*cell,r.lo[1]+cy as f32*cell]);
                        // Laid from the front, and from the side or from above where it would smear.
                        let t3=m.tris[id as usize-1];
                        let w=weights([r.lo[0]+cx as f32*cell,r.lo[1]+cy as f32*cell],t3.map(|i|{let p=self.screen[i as usize];[p[0],p[1]]})).map(|w|w.clamp(0.,1.));
                        let n=normalize(add(mul(m.soft[t3[0] as usize],w[0]),add(mul(m.soft[t3[1] as usize],w[1]),mul(m.soft[t3[2] as usize],w[2]+1e-6))));
                        let q=if n[2].abs()>0.45{[p[0],p[1]]}else if n[0].abs()>n[1].abs(){[p[2],p[1]]}else{[p[0],p[2]]};
                        t.at(q,wide)
                    });
                if run.map(|r|r.1)==ink{continue}
                if let Some((from,color))=run{
                    let (l,t)=(r.lo[0]+from as f32*cell-0.15,r.lo[1]+y as f32*cell-0.15);
                    let (h,b)=(r.lo[0]+x as f32*cell+0.15,r.lo[1]+(y+block) as f32*cell+0.15);
                    out.push(Stroke{pts:vec![[l,t],[h,t],[h,b],[l,b]],color,width:0.});
                }
                run=ink.map(|c|(x,c));
            }
        }
    }
}

/// The paint of an object, under its lines.
pub fn render(o:&Object3D,cam:&Camera)->Vec<Stroke>{
    let paint=crate::mouth::colours(o,&o.paint);
    if paint.is_empty(){return vec![]}
    view(o,cam).map_or(vec![],|v|v.render(&paint))
}

/// A fine line of colour stuck to the surface.
struct Hair{color:[u8;4],width:f32,grain:f32,pts:Vec<Option<Stuck>>}

fn noise(i:i32,j:u32)->f32{
    let mut h=(i as u32).wrapping_mul(0x9E3779B1)^j.wrapping_mul(0x85EBCA77);
    h^=h>>15;h=h.wrapping_mul(0x2C1B3C6D);h^=h>>12;h=h.wrapping_mul(0x297A2D39);h^=h>>15;
    (h>>8) as f32/16777216.
}
fn smooth(x:f32,j:u32)->f32{
    let i=x.floor();let f=x-i;let f=f*f*(3.-2.*f);
    noise(i as i32,j)*(1.-f)+noise(i as i32+1,j)*f
}
fn shade(c:[u8;4],k:f32,alpha:f32)->[u8;4]{
    let f=|v:u8|(if k<0.{v as f32*(1.+k)}else{v as f32+(255.-v as f32)*k}).round().clamp(0.,255.) as u8;
    [f(c[0]),f(c[1]),f(c[2]),(c[3] as f32*alpha).round() as u8]
}

/// Spreads a stroke into the hairs of its brush (kept from one frame to the next).
fn hairs(m:&Mesh,s:&PaintStroke)->Rc<Vec<Hair>>{
    thread_local!{static CACHE:RefCell<HashMap<u64,Rc<Vec<Hair>>>>=RefCell::new(HashMap::new());}
    let mut h=std::collections::hash_map::DefaultHasher::new();
    (m.key,s.brush,s.color,s.size.to_bits(),s.free,s.from.to_bits(),s.total.to_bits()).hash(&mut h);
    for d in &s.pts{(d.p.map(f32::to_bits),d.piece).hash(&mut h);}
    let key=h.finish();
    if let Some(v)=CACHE.with(|c|c.borrow().get(&key).cloned()){return v}
    let v=Rc::new(spread(m,s));
    CACHE.with(|c|{
        let mut c=c.borrow_mut();
        if c.len()>6000{c.clear();}
        c.insert(key,v.clone());
    });
    v
}

/// Same as `Mesh::lay`, remembered: only the end of a stroke changes while it is drawn.
fn lay(m:&Mesh,d:&Dab,free:bool,dir:V3,size:f32,spots:&[P2])->Rc<Vec<Option<Stuck>>>{
    thread_local!{static CACHE:RefCell<HashMap<u64,Rc<Vec<Option<Stuck>>>>>=RefCell::new(HashMap::new());}
    let mut h=std::collections::hash_map::DefaultHasher::new();
    (m.key,d.p.map(f32::to_bits),d.piece,free,dir.map(f32::to_bits),size.to_bits()).hash(&mut h);
    for s in spots{s.map(f32::to_bits).hash(&mut h);}
    let key=h.finish();
    if let Some(v)=CACHE.with(|c|c.borrow().get(&key).cloned()){return v}
    let v=Rc::new(m.lay(d,free,dir,size,spots));
    CACHE.with(|c|{
        let mut c=c.borrow_mut();
        if c.len()>20000{c.clear();}
        c.insert(key,v.clone());
    });
    v
}

fn spread(m:&Mesh,s:&PaintStroke)->Vec<Hair>{
    if s.pts.is_empty()||s.size<=0.{return vec![]}
    let unit=m.cell*26./7.65;
    let size=s.size;
    let half=size*0.5;
    let along=s.along();
    let end=*along.last().unwrap();
    let total=if s.total>0.{s.total}else{end}.max(1e-4);
    let (first,last)=(s.from==0.,end>=total*0.999);
    let count=s.pts.len();
    let dirs:Vec<V3>=(0..count).map(|i|{
        let d=sub(s.pts[(i+2).min(count-1)].p,s.pts[i.saturating_sub(2)].p);
        if len(d)<1e-5{[1.,0.13,0.]}else{normalize(d)}
    }).collect();
    // Each hair: colour, width, grain, and its points (dab, along, across).
    type Plan=(([u8;4],f32,f32),Vec<Option<(usize,P2)>>);
    let mut plan:Vec<Plan>=vec![];
    let lanes=|n:usize,w:f32|(0..n).map(move |k|if n==1{0.}else{(k as f32/(n-1) as f32*2.-1.)*(half-w*0.5)}).collect::<Vec<f32>>();
    // Rounded ends.
    let cap=|a:f32,w:f32|((half-w*0.5).powi(2)-a*a).max(0.).sqrt();
    match s.brush{
        1=>{
            let n=((size/(unit*0.022)) as usize).clamp(3,16);
            let w=size/n as f32*1.75;
            for (k,a) in lanes(n,w).into_iter().enumerate(){
                let k=k as u32;
                let color=shade(s.color,(noise(k as i32,71)-0.5)*0.26,1.);
                let mut pts=vec![];
                for i in 0..count{
                    let u=along[i]/total;
                    let press=if total<size{1.}else{0.22+0.78*(u.clamp(0.,1.)*std::f32::consts::PI).sin().max(0.).powf(0.45)};
                    let dry=u>0.5&&total>size*2.&&smooth(along[i]/(size*1.4),k+9)*0.6+u*0.5>0.9;
                    let late=total>size*2.&&(u<0.05*noise(k as i32,3)||u>1.-0.09*noise(k as i32,5));
                    if dry||late{pts.push(None);continue}
                    if i==0&&first&&total<size{pts.push(Some((i,[-cap(a,w),a])));}
                    pts.push(Some((i,[0.,a*press+(smooth(along[i]/size,k+40)-0.5)*w*0.5])));
                    if i==count-1&&last&&total<size{pts.push(Some((i,[cap(a,w),a])));}
                }
                plan.push(((color,w,0.),pts));
            }
        }
        2=>{
            let n=((size/(unit*0.011)) as usize).clamp(3,16);
            let w=size/n as f32*0.95;
            for (k,a) in lanes(n,w).into_iter().enumerate(){
                let k=k as u32;
                let mut pts=vec![];
                for i in 0..count{
                    if i==0&&first{pts.push(Some((i,[-cap(a,w)*(0.6+0.4*noise(k as i32,8)),a])));}
                    pts.push(Some((i,[0.,a+(smooth(along[i]/(size*0.5),k+20)-0.5)*w])));
                    if i==count-1&&last{pts.push(Some((i,[cap(a,w)*(0.6+0.4*noise(k as i32,11)),a])));}
                }
                plan.push(((shade(s.color,(noise(k as i32,6)-0.5)*0.14,0.78),w,unit*0.045),pts));
            }
        }
        3=>{
            let n=((size/(unit*0.02)) as usize).clamp(3,12);
            let w=size/n as f32;
            let edge=w*0.5;
            for (k,a) in lanes(n,w).into_iter().enumerate(){
                let rim=k==0||k==n-1;
                let side=if a<0.{1}else{2};
                let wave=|d:f32|1.+0.16*(smooth(d/(size*0.7),side)-0.5);
                let line=|a:f32|{
                    let mut pts=vec![];
                    for i in 0..count{
                        let a=a*wave(along[i]);
                        if i==0&&first{pts.push(Some((i,[-cap(a,w),a])));}
                        pts.push(Some((i,[0.,a])));
                        if i==count-1&&last{pts.push(Some((i,[cap(a,w),a])));}
                    }
                    pts
                };
                plan.push(((shade(s.color,0.,0.36),w,0.),line(a)));
                // Pigment gathers at the edge of the wash.
                if rim{plan.push(((shade(s.color,-0.12,0.3),edge,0.),line(a+a.signum()*(w-edge)*0.5)));}
            }
        }
        4=>{
            for i in 0..count{for k in 0..9u32{
                let j=(along[i]/(size*0.05)) as i32*31+k as i32;
                let (a,r)=(noise(j,13)*std::f32::consts::TAU,half*(-(1.-noise(j,14)*0.93).ln()*0.42).sqrt());
                let w=size*(0.05+0.05*noise(j,15));
                plan.push(((shade(s.color,0.,0.5),w.max(unit*0.008),0.),vec![Some((i,[r*a.cos(),r*a.sin()]))]));
            }}
        }
        5=>{
            let w=(size*0.06).clamp(unit*0.006,unit*0.02);
            for i in 0..count{for k in 0..5u32{
                let j=(along[i]/(size*0.05)) as i32*17+k as i32;
                let a=(noise(j,23)-0.5)*size*0.86;
                let l=size*(0.45+0.4*noise(j,24));
                let start=(noise(j,25)-0.7)*size*0.5;
                let lean=a*0.35+(noise(j,26)-0.5)*size*0.24;
                let color=shade(s.color,(noise(j,27)-0.5)*0.5,1.);
                let pts=(0..=3).map(|q|{let f=q as f32/3.;Some((i,[start+l*f,a+lean*f*f]))}).collect();
                plan.push(((color,w,0.),pts));
            }}
        }
        _=>{
            let n=((size/(unit*0.016)) as usize).clamp(1,18);
            let w=if n==1{size}else{size/n as f32*1.7};
            for a in lanes(n,w){
                let mut pts=vec![];
                for i in 0..count{
                    if i==0&&first&&n>1{pts.push(Some((i,[-cap(a,w),a])));}
                    pts.push(Some((i,[0.,a])));
                    if i==count-1&&last&&n>1{pts.push(Some((i,[cap(a,w),a])));}
                }
                plan.push(((s.color,w,0.),pts));
            }
        }
    }
    // All the offsets of one dab are laid together.
    let mut spots:Vec<Vec<P2>>=vec![vec![];count];
    for (i,q) in plan.iter().flat_map(|p|p.1.iter().flatten()){spots[*i].push(*q);}
    let laid:Vec<_>=(0..count).map(|i|lay(m,&s.pts[i],s.free,dirs[i],size*if s.brush==5{1.7}else{1.},&spots[i])).collect();
    let place=|s:&Stuck|{let [a,b,c]=m.tri(s.tri);add(mul(a,s.w[0]),add(mul(b,s.w[1]),mul(c,s.w[2])))};
    let mut next=vec![0;count];
    plan.into_iter().map(|((color,width,grain),list)|{
        let mut pts:Vec<Option<Stuck>>=vec![];
        let mut last:Option<(usize,V3)>=None;
        for p in list{
            let now=p.and_then(|(i,_)|{next[i]+=1;laid[i][next[i]-1].map(|s|(i,s))});
            let here=now.as_ref().map(|(i,s)|(*i,place(s)));
            // A hair never bridges a gap (open mouth, space between two limbs).
            if let (Some(a),Some(b))=(last,here){
                let run=len(sub(s.pts[a.0].p,s.pts[b.0].p)).max(size*if a.0==b.0{0.6}else{0.12});
                if len(sub(a.1,b.1))>run+size*0.25{pts.push(None);}
            }
            pts.push(now.map(|v|v.1));
            last=here;
        }
        Hair{color,width,grain,pts}
    }).collect()
}

/// A stroke of the brush on flat paper, `w` × `h` pixels, for the tool buttons.
pub fn sample(brush:u8,color:[u8;4],w:f32,h:f32,size:f32)->Vec<Stroke>{
    thread_local!{static PAPER:Rc<View>=Rc::new({
        let verts=vec![[-6.,-6.,0.],[6.,-6.,0.],[6.,6.,0.],[-6.,6.,0.]];
        let screen=verts.iter().map(|p:&V3|[p[0],-p[1],0.]).collect();
        let m=Mesh::new(1,verts,vec![[0,2,1],[0,3,2]],vec![0,0],vec![0],vec![0]);
        View::new(Rc::new(m),screen,1.)
    });}
    const K:f32=40.;
    let size=size/K;
    let reach=(w/K-size)*0.5;
    let pts=(0..=36).map(|i|{let u=i as f32/18.-1.;Dab::new([u*reach,(u*3.1).sin()*(h/K-size).max(0.)*0.36,0.],0)}).collect();
    let paint=Paint{fills:vec![],textures:vec![],strokes:vec![PaintStroke{brush,color,size,free:false,from:0.,total:0.,pts}]};
    let mut v=PAPER.with(|p|p.render(&paint));
    for s in &mut v{s.width*=K;for p in &mut s.pts{*p=[p[0]*K+w*0.5,p[1]*K+h*0.5];}}
    v
}
