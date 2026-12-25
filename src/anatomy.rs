use crate::obj3d::*;
use crate::sketch::{Lines,bounds};
use serde::{Serialize,Deserialize};

pub const KINDS:[&str;5]=["Libre · automatique","Humanoïde","Quadrupède","Oiseau","Insecte"];
pub const END:[usize;16]=[1,2,3,16,5,6,17,8,9,18,11,12,19,14,15,20];
pub const PARENT:[usize;16]=[0,0,1,2,1,4,5,1,7,8,0,10,11,0,13,14];
pub const LINKS:[(usize,usize);4]=[(2,4),(2,7),(0,10),(0,13)];

/// Skeletons made of bones that can be added and removed: the insect, and the person's own.
pub const INSECT:usize=4;
pub const OWN:usize=5;
/// Most bones in one of them, each of them possibly on both flanks.
pub const MOST:usize=128;
/// One bone of a skeleton that can be changed.
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Bone{
    pub name:String,
    /// Its two ends, among the points of the skeleton.
    pub from:usize,
    pub to:usize,
    /// The bone that carries it, always before it in the list. The first one carries itself.
    pub on:usize,
    /// Drawn once on a profile, it is found again on the other flank.
    #[serde(default)]
    pub both:bool,
    /// A finger bone: around which line it folds, measured along the bone, across it in the page
    /// and through the page. Its length tells how much it folds.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub fold:Option<V3>,
}
/// Bones that were possible at first: the numbers of their joints never change.
const FEW:usize=32;
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Default)]
pub struct Anatomy {
    pub kind:usize,
    pub points:Vec<[f32;2]>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub bones:Vec<Bone>,
}
/// The joint of a bone of a free skeleton. The numbers in between belong to the parts drawn
/// apart, and each bone keeps its own when others are added after it.
pub fn slot(bone:usize)->usize{if bone<16{bone}else if bone<FEW{48+bone}else{80+FEW+(bone-FEW)*2}}
/// The same on the far flank.
pub fn far(bone:usize)->usize{if bone<FEW{80+bone}else{81+FEW+(bone-FEW)*2}}
pub const SLOTS:usize=80+FEW+(MOST-FEW)*2;
/// The three joints of the tail of the four-legged skeleton: the numbers that its bones take
/// when it becomes a free one with all its legs.
pub const TAILS:[usize;3]=[64,65,66];
pub const TAIL_NAMES:[&str;3]=["Queue","Milieu de la queue","Bout de la queue"];
/// Points of the ready-made skeletons, and of the one that has a tail.
const PLAIN:usize=21;
const TAILED:usize=PLAIN+4;
/// Which bone a joint belongs to, and whether it is the far one.
pub fn unslot(joint:usize)->Option<(usize,bool)>{
    match joint{0..=15=>Some((joint,false)),64..=79=>Some((joint-48,false)),80..=111=>Some((joint-80,true)),
        112..SLOTS=>Some((FEW+(joint-112)/2,joint%2==1)),_=>None}
}
fn seg_near(p:[f32;2],a:[f32;2],b:[f32;2])->f32{
    let d=[b[0]-a[0],b[1]-a[1]];
    let f=(((p[0]-a[0])*d[0]+(p[1]-a[1])*d[1])/(d[0]*d[0]+d[1]*d[1]).max(1e-9)).clamp(0.,1.);
    (p[0]-a[0]-d[0]*f).hypot(p[1]-a[1]-d[1]*f)
}

/// What can be changed in a free skeleton.
impl Anatomy{
    /// Its bones are its own, instead of the sixteen of the ready-made skeletons.
    pub fn free(&self)->bool{
        !self.bones.is_empty()&&self.bones.len()<=MOST&&self.bones.iter().enumerate().all(|(i,b)|b.from<self.points.len()&&b.to<self.points.len()&&(b.on<i||i==0&&b.on==0))
    }
    /// Same bones hung the same way: the poses still mean something.
    pub fn alike(&self,o:&Self)->bool{
        self.kind==o.kind&&self.bones.len()==o.bones.len()&&self.bones.iter().zip(&o.bones).all(|(a,b)|a.on==b.on&&a.both==b.both)
    }
    /// The same bones, then others: a pose of the first ones is still good.
    pub fn extends(&self,o:&Self)->bool{
        self.kind==o.kind&&o.free()&&self.bones.len()>o.bones.len()&&self.bones.iter().zip(&o.bones).all(|(a,b)|a.on==b.on&&a.both==b.both)
    }
    pub fn ends(&self,bone:usize)->[[f32;2];2]{let b=&self.bones[bone];[self.points[b.from],self.points[b.to]]}
    /// Bones that hang one from the other on a flank, each group with the first one of them.
    pub fn limbs(&self)->Vec<Vec<usize>>{
        let mut v:Vec<Vec<usize>>=vec![];
        for (i,b) in self.bones.iter().enumerate(){
            if !b.both{continue}
            match v.iter_mut().find(|l|l.contains(&b.on)){Some(l)=>l.push(i),None=>v.push(vec![i])}
        }
        v
    }
    pub fn middle(&self)->Vec<usize>{(0..self.bones.len()).filter(|&i|!self.bones[i].both).collect()}
    /// The bone that a point is closest to.
    pub fn nearest(&self,among:&[usize],p:[f32;2])->Option<(usize,f32)>{
        among.iter().map(|&i|{let [a,b]=self.ends(i);(i,seg_near(p,a,b))}).min_by(|a,b|a.1.total_cmp(&b.1))
    }
    /// The bone of the head, by its name.
    pub fn skull(&self)->Option<usize>{
        self.bones.iter().position(|b|{let n=b.name.trim().to_lowercase();n.starts_with("tête")||n.starts_with("tete")||n.starts_with("crâne")})
    }
    /// Adds a bone, from a point that exists or a new one. Gives its number.
    pub fn grow(&mut self,on:usize,from:Result<usize,[f32;2]>,to:[f32;2])->Option<usize>{
        if self.bones.len()>=MOST||on>=self.bones.len(){return None}
        let from=from.unwrap_or_else(|p|{self.points.push(p);self.points.len()-1});
        self.points.push(to);
        let n=self.bones.len();
        let name=(n+1..).map(|k|format!("Os {k}")).find(|s|self.bones.iter().all(|b|b.name!=*s)).unwrap();
        self.bones.push(Bone{name,from,to:self.points.len()-1,on,both:self.bones[on].both,fold:None});
        Some(n)
    }
    /// The bone and everything that hangs from it.
    pub fn branch(&self,bone:usize)->Vec<usize>{
        let mut v=vec![bone];
        for i in bone+1..self.bones.len(){if v.contains(&self.bones[i].on){v.push(i);}}
        v
    }
    pub fn cut(&mut self,bone:usize){
        if bone==0||bone>=self.bones.len(){return}
        let gone=self.branch(bone);
        let kept:Vec<usize>=(0..self.bones.len()).filter(|i|!gone.contains(i)).collect();
        let place=|i:usize|kept.iter().position(|&k|k==i).unwrap();
        self.bones=kept.iter().map(|&i|{let b=&self.bones[i];Bone{on:place(b.on),..b.clone()}}).collect();
        self.tidy();
    }
    /// On both flanks or in the middle, with what hangs from it.
    pub fn double(&mut self,bone:usize,both:bool){
        if bone==0{return}
        for i in self.branch(bone){self.bones[i].both=both;}
        // What carries it cannot be on one flank only.
        let mut i=bone;
        while !both&&self.bones[i].on>0&&self.bones[self.bones[i].on].both{i=self.bones[i].on;self.bones[i].both=false;}
    }
    /// The joints that can be moved, with their names.
    pub fn joints(&self)->Vec<(usize,String)>{
        let mut v:Vec<(usize,String)>=self.bones.iter().enumerate().skip(1).map(|(i,b)|(slot(i),if b.both{format!("{} (près)",b.name)}else{b.name.clone()})).collect();
        v.extend(self.bones.iter().enumerate().filter(|b|b.1.both).map(|(i,b)|(far(i),format!("{} (loin)",b.name))));
        v
    }
    /// Which joint each one hangs from.
    pub fn carriers(&self)->Vec<(usize,usize)>{
        let mut v:Vec<(usize,usize)>=self.bones.iter().enumerate().skip(1).map(|(i,b)|(slot(i),slot(b.on))).collect();
        v.extend(self.bones.iter().enumerate().filter(|b|b.1.both).map(|(i,b)|(far(i),if self.bones[b.on].both{far(b.on)}else{slot(b.on)})));
        v
    }
    /// The bones that a closed shape covers, among some of them.
    pub fn covered(&self,inside:&dyn Fn([f32;2])->bool,[l,b,r,t]:[f32;4],among:&[usize])->Vec<(usize,f32)>{
        let mut votes=vec![0f32;self.bones.len()];
        for x in 0..14{for y in 0..14{
            let p=[l+(r-l)*(x as f32+0.5)/14.,b+(t-b)*(y as f32+0.5)/14.];
            if inside(p){if let Some((i,_))=self.nearest(among,p){votes[i]+=1.;}}
        }}
        let all=votes.iter().sum::<f32>().max(1.);
        votes.into_iter().map(|v|v/all).enumerate().filter(|v|v.1>0.).collect()
    }
    fn made(kind:usize,list:&[(&str,usize,bool,[f32;4])])->Self{
        let mut a=Self{kind,..Default::default()};
        for (name,on,both,[x,y,u,v]) in list{
            let from=a.points.iter().position(|p|p==&[*x,*y]).unwrap_or_else(||{a.points.push([*x,*y]);a.points.len()-1});
            a.points.push([*u,*v]);
            a.bones.push(Bone{name:(*name).into(),from,to:a.points.len()-1,on:*on,both:*both,fold:None});
        }
        a
    }
    /// Six legs and two antennae: from its side, nose to the right, or from above, head up.
    pub fn insect(side:bool)->Self{
        if side{
            return Self::made(INSECT,&[("Thorax",0,false,[126.,148.,196.,142.]),("Tête",0,false,[202.,142.,248.,146.]),("Abdomen",0,false,[120.,150.,30.,176.]),
                ("Antenne",1,true,[236.,128.,262.,92.]),("Bout d’antenne",3,true,[262.,92.,288.,84.]),
                ("Cuisse avant",0,true,[186.,160.,214.,186.]),("Patte avant",5,true,[214.,186.,226.,250.]),("Pied avant",6,true,[226.,250.,246.,264.]),
                ("Cuisse milieu",0,true,[162.,164.,170.,198.]),("Patte milieu",8,true,[170.,198.,160.,252.]),("Pied milieu",9,true,[160.,252.,178.,266.]),
                ("Cuisse arrière",0,true,[138.,162.,108.,186.]),("Patte arrière",11,true,[108.,186.,84.,250.]),("Pied arrière",12,true,[84.,250.,66.,266.])])
        }
        let mut list:Vec<(String,usize,[f32;4])>=vec![("Thorax".into(),0,[150.,170.,150.,112.]),("Tête".into(),0,[150.,106.,150.,66.]),("Abdomen".into(),0,[150.,178.,150.,276.])];
        for (s,word) in [(1.,"gauche"),(-1.,"droite")]{
            let at=|v:[f32;4]|[150.+v[0]*s,v[1],150.+v[2]*s,v[3]];
            list.push((format!("Antenne {word}"),1,at([10.,66.,40.,24.])));
            for (name,a,b) in [("avant",[20.,118.,58.,88.],[58.,88.,92.,52.]),("milieu",[22.,142.,68.,140.],[68.,140.,112.,156.]),("arrière",[20.,164.,60.,192.],[60.,192.,92.,248.])]{
                list.push((format!("Cuisse {name} {word}"),0,at(a)));
                let on=list.len()-1;
                list.push((format!("Patte {name} {word}"),on,at(b)));
            }
        }
        Self::made(INSECT,&list.iter().map(|(n,on,p)|(n.as_str(),*on,false,*p)).collect::<Vec<_>>())
    }
    /// A ready-made skeleton as bones that can be changed. The joints keep their numbers when
    /// every limb has its own; `once`: limbs (front, hind) drawn a single time for both flanks;
    /// `bare`: without the front ones, which are parts drawn apart.
    pub fn loose(&self,once:[bool;2],bare:bool)->Self{
        if self.free()||!self.active(){return self.clone()}
        let human=["Bassin","Buste","Cou","Tête","Bras gauche","Avant-bras gauche","Main gauche","Bras droit","Avant-bras droit","Main droite",
            "Cuisse gauche","Jambe gauche","Pied gauche","Cuisse droite","Jambe droite","Pied droit"];
        let mut a=Self{kind:OWN,points:self.points.clone(),bones:vec![]};
        let mut place=[0;16];
        for i in 0..16{
            let front=matches!(i,4..=9);
            if front&&bare||once[0]&&matches!(i,7..=9)||once[1]&&i>=13{continue}
            let both=if front{once[0]}else{i>=10&&once[1]};
            let mut name=self.label(i,human[i]).to_owned();
            if both{for w in [" gauches"," gauche"," proche"]{name=name.trim_end_matches(w).into();}}
            place[i]=a.bones.len();
            a.bones.push(Bone{name,from:i,to:END[i],on:place[PARENT[i]],both,fold:None});
        }
        if self.tail().is_some(){for (k,name) in TAIL_NAMES.into_iter().enumerate(){
            let on=if k==0{0}else{a.bones.len()-1};
            a.bones.push(Bone{name:name.into(),from:PLAIN+k,to:PLAIN+k+1,on,both:false,fold:None});
        }}
        a.tidy();
        a
    }
    /// Forgets the points that no bone uses.
    fn tidy(&mut self){
        let used:Vec<usize>=(0..self.points.len()).filter(|p|self.bones.iter().any(|b|b.from==*p||b.to==*p)).collect();
        self.points=used.iter().map(|&p|self.points[p]).collect();
        for b in &mut self.bones{for p in [&mut b.from,&mut b.to]{*p=used.iter().position(|u|u==p).unwrap();}}
    }
    /// The one bone a new skeleton begins with, inside the drawing.
    pub fn seed([l,t,r,b]:[f32;4],side:bool)->Self{
        let at=|x:f32,y:f32|[l+(r-l)*x,t+(b-t)*y];
        let ([x,y],[u,v])=if side{(at(0.3,0.45),at(0.62,0.42))}else{(at(0.5,0.58),at(0.5,0.32))};
        Self::made(OWN,&[("Corps",0,false,[x,y,u,v])])
    }
    /// Moves the points from one frame to another.
    pub fn framed(mut self,from:[f32;4],to:[f32;4])->Self{
        let k=|i:usize|(to[i+2]-to[i])/(from[i+2]-from[i]).max(1.);
        for p in &mut self.points{for i in 0..2{p[i]=to[i]+(p[i]-from[i])*k(i);}}
        self
    }
}

impl Anatomy {
    pub fn active(&self)->bool{self.points.len()==PLAIN && (1..=3).contains(&self.kind)||self.points.len()==TAILED&&self.kind==2||self.free()}
    /// Where the tail of a four-legged skeleton turns, from the body to its tip.
    pub fn tail(&self)->Option<[[f32;2];4]>{
        (self.kind==2&&self.bones.is_empty()&&self.points.len()==TAILED).then(||[0,1,2,3].map(|k|self.points[PLAIN+k]))
    }
    pub fn set_tail(&mut self,tail:[[f32;2];4]){
        if self.kind!=2||!self.bones.is_empty()||self.points.len()<PLAIN{return}
        self.points.truncate(PLAIN);self.points.extend(tail);
    }
    /// The bones of a ready-made skeleton as pairs of points, with what joins them.
    pub fn segments(&self)->Vec<(usize,usize)>{
        let mut v:Vec<(usize,usize)>=END.into_iter().enumerate().chain(LINKS).collect();
        if self.tail().is_some(){v.push((0,PLAIN));v.extend((PLAIN..TAILED-1).map(|k|(k,k+1)));}
        v
    }
    /// Where a bone turns.
    pub fn point(&self,i:usize)->V3{
        let i=if self.free(){self.bones[i].from}else{i};
        let [x,y]=self.points[i];[x,y,0.]
    }
    /// The other end of a bone.
    pub fn tip(&self,i:usize)->V3{
        let [x,y]=self.points[if self.free(){self.bones[i].to}else{END[i]}];[x,y,0.]
    }
    pub fn count(&self)->usize{if self.free(){self.bones.len()}else{16}}
    pub fn parent(&self,i:usize)->usize{if self.free(){self.bones[i].on}else{PARENT[i]}}
    pub fn joint(&self,i:usize)->usize{if self.free(){slot(i)}else{i}}
    pub fn label(&self,i:usize,default:&'static str)->&'static str{
        match (self.kind,i){
            (2,1)=>"Dos",
            (2,4..=15)=>["Épaule proche","Coude proche","Patte avant proche",
                "Épaule éloignée","Coude éloigné","Patte avant éloignée",
                "Hanche proche","Genou proche","Patte arrière proche",
                "Hanche éloignée","Genou éloigné","Patte arrière éloignée"][i-4],
            (3,4..=15)=>["Aile gauche","Coude gauche","Plumes gauches",
                "Aile droite","Coude droit","Plumes droites",
                "Cuisse gauche","Patte gauche","Serre gauche",
                "Cuisse droite","Patte droite","Serre droite"][i-4],
            _=>default,
        }
    }
    pub fn preset(kind:usize)->Self{
        let points=match kind {
            // The joints of the mannequin that Croquade once offered, standing on the sheet.
            1=>vec![[150.,159.],[150.,134.],[150.,72.],[150.,55.5],
                [182.4,77.],[185.3,129.],[186.7,169.5],[117.6,77.],[114.7,129.],[113.3,169.5],
                [164.4,160.],[163.3,223.],[162.8,284.5],[135.6,160.],[136.7,223.],[137.2,284.5],
                [150.,24.],[187.,190.],[113.,190.],[165.5,297.],[134.5,297.]],
            2=>vec![[73.,157.],[146.,143.],[205.,131.],[238.,98.],
                [213.,157.],[201.,216.],[214.,280.],[181.,150.],[164.,210.],[162.,268.],
                [77.,171.],[101.,218.],[82.,282.],[51.,166.],[50.,213.],[28.,269.],
                [278.,77.],[236.,291.],[180.,279.],[103.,294.],[49.,279.]],
            3=>vec![[150.,245.],[150.,207.],[150.,174.],[150.,151.],
                [209.,161.],[221.,198.],[233.,233.],[91.,161.],[79.,198.],[67.,233.],
                [181.,253.],[182.,269.],[180.,285.],[119.,253.],[118.,269.],[120.,285.],
                [150.,59.],[238.,254.],[62.,254.],[204.,292.],[96.,292.]],
            _=>vec![]
        };
        Self{kind,points,bones:vec![]}
    }
    /// Skeletons for a drawing seen from the side, nose to the right.
    pub fn profile(kind:usize)->Self{
        let both=|spine:[[f32;2];4],arm:[[f32;2];4],leg:[[f32;2];4],top:[f32;2]|{
            let mut v=spine.to_vec();
            for l in [arm,arm,leg,leg]{v.extend(&l[..3]);}
            v.extend([top,arm[3],arm[3],leg[3],leg[3]]);
            v
        };
        let points=match kind{
            1=>both([[150.,159.],[150.,134.],[150.,72.],[149.5,55.5]],[[150.,77.],[148.6,129.],[150.7,169.5],[152.,190.]],
                [[150.,160.],[150.,223.],[148.6,284.5],[170.,296.]],[151.,24.]),
            3=>both([[108.,205.],[136.,185.],[170.,160.],[188.,128.]],[[165.,165.],[132.,190.],[96.,212.],[66.,226.]],
                [[146.,218.],[152.,248.],[146.,282.],[168.,293.]],[206.,62.]),
            _=>{
                let mut a=Self::preset(kind);
                a.set_tail([[53.,137.],[29.,126.],[15.,94.],[12.,66.]]);
                return a
            }
        };
        Self{kind,points,bones:vec![]}
    }
    pub fn normalized(&self,lines:&Lines)->Self{
        let [l,t,r,b]=bounds(lines);
        let mut a=self.clone();
        let k=7.65/(b-t).max(0.01);
        for p in &mut a.points{*p=[(p[0]-(l+r)*0.5)*k,((t+b)*0.5-p[1])*k];}
        a
    }
    pub fn world(&self,o:&Object3D,cam:&Camera)->Vec<Aff>{
        let mut out=vec![o.global(cam)];
        for i in 1..self.count(){
            let p=self.point(i);
            let r=euler(o.joint(self.joint(i)));
            out.push(out[self.parent(i)].then(&Aff{m:r,t:sub(p,mv(&r,p))}));
        }
        out
    }
    pub fn skin(&self,world:&[Aff],x:f32,y:f32)->Aff{
        let p=[x,y,0.];
        if self.free(){
            let mut a=Aff{m:[[0.;3];3],t:[0.;3]};
            let weights:Vec<f32>=(0..self.bones.len()).map(|i|{let [a,b]=self.ends(i);let d=seg_near([x,y],a,b);1./(d*d+0.03).powi(3)}).collect();
            let sum=weights.iter().sum::<f32>();
            for (w,b) in weights.iter().zip(world){
                let k=w/sum;
                a.t=add(a.t,mul(b.t,k));
                for j in 0..3{a.m[j]=add(a.m[j],mul(b.m[j],k));}
            }
            return a
        }
        // The entire cranium follows one joint. Blend only across the neck.
        let neck=self.point(3);
        let axis=normalize(sub(self.point(16),neck));
        let h=dot(sub(p,neck),axis);
        let head=if self.kind==2{
            ((h+0.12)/0.31).clamp(0.,1.)
        }else{
            let lateral=len(cross(sub(p,neck),axis));
            let extent=len(sub(self.point(16),neck))*1.28;
            ((h+0.10)/0.3).clamp(0.,1.)*((extent+0.45-lateral)/0.45).clamp(0.,1.)
        };
        if head>=1.{return world[3]}
        let mut weights=[0.;16];
        let mut sum=0.;
        for i in 0..16{
            if i==3{continue}
            let a=self.point(i);
            let d=sub(self.point(END[i]),a);
            let u=sub(p,a);
            let q=sub(u,mul(d,(dot(u,d)/dot(d,d).max(0.0001)).clamp(0.,1.)));
            let dist=dot(q,q)+0.035;
            let mut w=if i<2{2.8}else{1.};
            if self.kind!=2 && (4..10).contains(&i){
                let root=self.point(if i<7 {4}else{7});
                let spine=self.point(1);
                let side=(root[0]-spine[0]).signum();
                let reach=(root[0]-spine[0]).abs();
                let k=((x-spine[0])*side-reach*0.78)/(0.25*reach+0.001);
                w*=k.clamp(0.,1.).powi(3);
                if self.kind==3{
                    let end=self.point(if i<7 {17}else{18});
                    let vertical=(y-end[1]+0.12)/0.42;
                    w*=vertical.clamp(0.,1.).powi(4);
                }
            }
            weights[i]=w/(dist*dist*dist);
            sum+=weights[i];
        }
        let mut a=Aff{m:[[0.;3];3],t:[0.;3]};
        for (i,w) in weights.into_iter().enumerate(){
            let k=if i==3{head}else{(1.-head)*w/sum};
            a.t=add(a.t,mul(world[i].t,k));
            for j in 0..3{a.m[j]=add(a.m[j],mul(world[i].m[j],k));}
        }
        a
    }
}

// Offset a freehand centreline on both sides and round off the two ends.
// The closed outline can then use the same circular relief as the rest.
pub fn tube(path:&[[f32;2]],radius:f32)->Vec<[f32;2]>{
    let mut pts=vec![];
    for &p in path{
        if pts.last().is_none_or(|q:&[f32;2]|(q[0]-p[0]).hypot(q[1]-p[1])>1.){
            pts.push(p);
        }
    }
    if pts.len()<2{return vec![]}
    let mut edge=vec![];
    for _ in 0..2{
        for i in 0..pts.len(){
            let a=pts[i.saturating_sub(1)];
            let b=pts[(i+1).min(pts.len()-1)];
            let angle=(b[1]-a[1]).atan2(b[0]-a[0])-std::f32::consts::FRAC_PI_2;
            for k in 0..=if i+1==pts.len(){12}else{0}{
                let t=angle+std::f32::consts::PI*k as f32/12.;
                edge.push([pts[i][0]+radius*t.cos(),pts[i][1]+radius*t.sin()]);
            }
        }
        pts.reverse();
    }
    edge.push(edge[0]);
    edge
}

pub fn lantern()->Lines{
    let mut lines=vec![
        vec![[119.,17.],[181.,17.],[188.,50.],[176.,73.],[124.,73.],[112.,50.],[119.,17.]],
        vec![[123.,36.],[177.,36.],[174.,55.],[126.,55.],[123.,36.]],
        vec![[138.,42.],[138.,49.]],vec![[162.,42.],[162.,49.]],
        vec![[114.,89.],[186.,89.],[172.,137.],[181.,174.],[119.,174.],[128.,137.],[114.,89.]],
        vec![[121.,108.],[179.,108.]],vec![[131.,133.],[169.,133.]],
        tube(&[[150.,73.],[150.,89.]],8.)
    ];
    for s in [-1.,1.]{
        let p=|x:f32,y:f32|[150.+x*s,y];
        lines.push(tube(&[p(35.,95.),p(49.,136.),p(57.,176.)],6.));
        lines.push(tube(&[p(19.,172.),p(24.,232.),p(25.,286.)],7.));
        lines.push(tube(&[p(57.,176.),p(63.,196.)],10.));
        lines.push(tube(&[p(25.,286.),p(41.,298.)],11.));
    }
    lines
}

/// The skeleton of the sample robot.
pub fn lantern_bones()->Anatomy{
    Anatomy{kind:1,points:vec![[150.,171.],[150.,138.],[150.,92.],[150.,75.],
        [185.,95.],[199.,136.],[207.,176.],[115.,95.],[101.,136.],[93.,176.],
        [169.,175.],[174.,232.],[175.,286.],[131.,175.],[126.,232.],[125.,286.],
        [150.,26.],[213.,196.],[87.,196.],[191.,298.],[109.,298.]],bones:vec![]}
}

/// The sample cat, nose to the right: back, neck and muzzle in one line, slim legs drawn once
/// for both flanks. With its skeleton, and the line of its mouth from the lips to the hinge of the jaw.
pub fn cat()->([Lines;2],Anatomy,Vec<[f32;2]>){
    let flow=crate::solid::pieces::flow;
    let leg=|path:&[[f32;2]],r:f32|tube(&flow(path),r);
    let lines=vec![
        flow(&[[48.,131.],[66.,121.],[92.,119.],[120.,126.],[148.,130.],[172.,122.],[192.,107.],[209.,88.],[218.,66.],[229.,52.],[246.,47.],[262.,51.],[274.,64.],[283.,77.],[296.,84.],[298.,91.],[293.,101.],[280.,109.],[262.,111.],[247.,115.],[237.,128.],[232.,148.],[226.,170.],[210.,180.],[186.,181.],[160.,177.],[136.,178.],[112.,186.],[84.,190.],[58.,183.],[43.,164.],[42.,146.],[48.,131.]]),
        // Ear.
        flow(&[[221.,66.],[220.,50.],[223.,33.],[234.,41.],[243.,54.],[234.,66.],[221.,66.]]),
        // Tail.
        leg(&[[56.,140.],[34.,129.],[18.,102.],[13.,66.]],6.5),
        // One hind leg and one front leg: the other flank has the same.
        leg(&[[77.,166.],[98.,214.],[84.,276.],[88.,291.],[104.,296.]],9.),
        leg(&[[212.,157.],[203.,214.],[213.,276.],[219.,290.],[235.,294.]],8.5),
        // Eye and its pupil.
        flow(&[[250.,71.],[255.,65.5],[262.,65.],[267.,70.5],[262.,75.5],[254.,76.],[250.,71.]]),
        flow(&[[261.5,66.5],[260.3,70.5],[261.5,74.5]]),
    ];
    // From the front: a slender animal, small ears apart.
    let half=[[0.,47.],[15.,50.],[24.,62.],[25.,78.],[19.,95.],[15.,108.],[19.,128.],[25.,150.],[25.,172.],[15.,186.],[0.,189.]];
    let mut ring:Vec<[f32;2]>=half.iter().map(|p|[150.+p[0],p[1]]).collect();
    ring.extend(half.iter().rev().skip(1).map(|p|[150.-p[0],p[1]]));
    let mut front=vec![flow(&ring)];
    for s in [-1.,1.]{
        let p=|x:f32,y:f32|[150.+x*s,y];
        front.push(flow(&[p(7.,60.),p(12.,46.),p(19.,33.),p(24.,46.),p(24.,64.),p(15.,64.),p(7.,60.)]));
        front.push(tube(&[p(15.,160.),p(15.,220.),p(15.,296.)],9.));
    }
    let points=vec![[73.,157.],[146.,151.],[205.,136.],[232.,96.],
        [212.,157.],[203.,214.],[213.,276.],[212.,157.],[203.,214.],[213.,276.],
        [77.,166.],[98.,214.],[84.,276.],[77.,166.],[98.,214.],[84.,276.],
        [276.,78.],[235.,294.],[235.,294.],[104.,296.],[104.,296.],
        [56.,140.],[34.,129.],[18.,102.],[13.,66.]];
    ([lines,front],Anatomy{kind:2,points,bones:vec![]},vec![[297.,91.5],[287.,94.],[275.,94.],[262.,90.]])
}

/// A first sketch of an animal, for the checks.
pub fn quadruped()->Lines{
    vec![
        vec![[48.,129.],[89.,118.],[147.,131.],[188.,112.],[211.,88.],[219.,61.],[221.,33.],[236.,54.],[250.,49.],[270.,58.],[280.,78.],[297.,84.],[285.,102.],[244.,107.],[231.,145.],[228.,171.],[194.,183.],[137.,179.],[97.,188.],[61.,185.],[42.,163.],[48.,129.]],
        tube(&[[53.,137.],[29.,126.],[15.,94.],[12.,66.]],7.),
        tube(&[[77.,171.],[101.,218.],[82.,282.],[103.,294.]],11.),
        tube(&[[51.,166.],[50.,213.],[28.,269.],[49.,279.]],9.),
        tube(&[[213.,157.],[201.,216.],[214.,280.],[236.,291.]],10.),
        tube(&[[181.,150.],[164.,210.],[162.,268.],[180.,279.]],9.),
        vec![[250.,69.],[258.,65.],[264.,72.],[257.,77.],[250.,69.]],
        vec![[278.,95.],[288.,95.]],
    ]
}

/// An ant from its side, each leg and antenna drawn once.
pub fn ant()->Lines{
    let a=Anatomy::insect(true);
    let oval=|x:f32,y:f32,w:f32,h:f32,lean:f32|(0..=32).map(|k|{let t=k as f32*std::f32::consts::TAU/32.;let (u,v)=(w*t.cos(),h*t.sin());let (s,c)=lean.sin_cos();[x+u*c-v*s,y+u*s+v*c]}).collect::<Vec<_>>();
    let limb=|list:&[usize],r:f32|{let mut p=vec![a.ends(list[0])[0]];p.extend(list.iter().map(|&b|a.ends(b)[1]));tube(&p,r)};
    vec![oval(76.,164.,56.,34.,-0.3),oval(162.,146.,44.,22.,-0.08),oval(228.,142.,30.,25.,0.15),
        limb(&[5,6,7],4.5),limb(&[8,9,10],4.5),limb(&[11,12,13],4.5),limb(&[3,4],3.),oval(238.,136.,5.,6.,0.)]
}

#[test]
fn pose_guides_follow_their_own_rig(){
    let cam=Camera::default();
    let mut sheet=image::RgbaImage::new(1200,820);
    for kind in 1..=3{
        let lines=match kind {1=>lantern(),2=>quadruped(),_=>crate::sketch::owl()[0].clone()};
        let mut o=crate::sketch::fit(&lines).unwrap();
        o.anatomy=if kind==1{lantern_bones()}else{Anatomy::preset(kind)}.normalized(&lines);
        if kind==3{o.profile=crate::sketch::owl()[1].clone();}
        o.size=43.;
        let before=o.joint_handles(&cam);
        let point=|i:usize|before.iter().find(|e|e.0==i).unwrap().2;
        for pose in 0..2{
            if pose==1{
                o.rotate_joint_on_screen(3,0.42,&cam);
                let after=o.joint_handles(&cam);
                assert_ne!(after[2].2,point(3));
                assert_eq!(after[3].2,point(4));
                assert_eq!(after[9].2,point(10));
                o.set_joint(4,[0.,0.,0.55]);
                o.set_joint(5,[0.,0.,0.24]);
            }
            let d=crate::model::Drawing{strokes:vec![],objects:vec![o.clone()]};
            let tile=crate::export::render_image(&d,&cam,960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,280,65,400,410).to_image(),(kind-1) as i64*400,pose*410);
        }
        o.rot[0]=0.58;
        let before_turn=crate::ink::render(&o,&cam);
        o.set_joint(3,[0.34,-0.23,0.]);
        let turned=crate::ink::render(&o,&cam);
        assert!(!turned.is_empty() && turned!=before_turn);
        let copy:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert_eq!(copy.anatomy,o.anatomy);
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/rigs.png").unwrap();
}
