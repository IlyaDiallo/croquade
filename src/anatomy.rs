use crate::obj3d::*;
use crate::sketch::{Lines,bounds};
use serde::{Serialize,Deserialize};

pub const KINDS:[&str;4]=["Libre · automatique","Humanoïde","Quadrupède","Oiseau"];
pub const END:[usize;16]=[1,2,3,16,5,6,17,8,9,18,11,12,19,14,15,20];
pub const PARENT:[usize;16]=[0,0,1,2,1,4,5,1,7,8,0,10,11,0,13,14];
pub const LINKS:[(usize,usize);4]=[(2,4),(2,7),(0,10),(0,13)];

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Default)]
pub struct Anatomy {
    pub kind:usize,
    pub points:Vec<[f32;2]>,
}

impl Anatomy {
    pub fn active(&self)->bool{self.points.len()==21 && (1..=3).contains(&self.kind)}
    pub fn point(&self,i:usize)->V3{
        let [x,y]=self.points[i];[x,y,0.]
    }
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
            1=>vec![[150.,171.],[150.,138.],[150.,92.],[150.,75.],
                [185.,95.],[199.,136.],[207.,176.],[115.,95.],[101.,136.],[93.,176.],
                [169.,175.],[174.,232.],[175.,286.],[131.,175.],[126.,232.],[125.,286.],
                [150.,26.],[213.,196.],[87.,196.],[191.,298.],[109.,298.]],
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
        Self{kind,points}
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
        for i in 1..16{
            let p=self.point(i);
            let r=euler(o.joint(i));
            out.push(out[PARENT[i]].then(&Aff{m:r,t:sub(p,mv(&r,p))}));
        }
        out
    }
    pub fn skin(&self,world:&[Aff],x:f32,y:f32)->Aff{
        let p=[x,y,0.];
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

#[test]
fn pose_guides_follow_their_own_rig(){
    let cam=Camera::default();
    let mut sheet=image::RgbaImage::new(1200,820);
    for kind in 1..=3{
        let lines=match kind {1=>lantern(),2=>quadruped(),_=>crate::sketch::owl()[0].clone()};
        let mut o=crate::sketch::fit(&lines).unwrap();
        o.anatomy=Anatomy::preset(kind).normalized(&lines);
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
