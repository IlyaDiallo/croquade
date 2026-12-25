use super::*;

#[derive(Clone,Copy,PartialEq,Serialize,Deserialize,Debug)]
#[serde(default)]
pub struct Style {
    pub head:f32,pub wide:f32,pub height:f32,pub jaw:f32,pub mass:f32,
    pub waist:f32,pub top:u8,pub pants:u8,pub ease:f32,pub sleeves:f32,pub hem:f32,
}
impl Default for Style {
 fn default()->Self {Self{head:1.,wide:1.,height:1.,jaw:1.,mass:1.,waist:1.,top:1,pants:1,ease:1.,sleeves:0.43,hem:0.98}}
}
pub fn preset(id:&str)->Style{
 let mut s=Style::default();
 match id{
 "studio_adulte"=>{s.top=0;s.pants=0;}
 "studio_svelte"=>{s.mass=0.86;s.waist=0.86;s.height=1.08;s.jaw=0.88;s.top=2;s.sleeves=0.96;}
 "studio_fort"=>{s.mass=1.27;s.waist=1.22;s.wide=1.1;s.jaw=1.16;s.top=3;s.sleeves=1.;}
 "studio_junior"=>{s.head=1.14;s.height=0.92;s.pants=2;s.hem=0.45;}
 _=>{}
 }
 s
}
pub fn models(v:&mut Vec<Template>){
 for (id,name,heads,shoulder,hip) in [
 ("studio_adulte","Mannequin",7.65,0.82,0.63),("studio_svelte","Élancé",7.85,0.71,0.67),
 ("studio_fort","Robuste",7.2,0.88,0.71),("studio_junior","Enfant",5.65,0.66,0.56)]{
 let mut t=build_human(&Human{id,name,heads,shoulder,hip,thick:1.,bust:0.});
 for i in 10..16 {t.bones[i].pivot[0]*=1.13;}
 t.parts=pattern(&t,preset(id)).0;
 t.eyes.as_mut().unwrap().part=0;
 t.mouth.as_mut().unwrap().part=1;
 t.default_rot=[0.13,0.,0.];
 t.default_size=fit_size(&t.parts)*1.44;
 v.push(t);
 }
}
// Fixed order keeps paint and individual volume edits attached across outfit changes.
type Seam=(usize,Vec<[f32;2]>);
pub(super) fn pattern(t:&Template,s:Style)->(Vec<PartDef>,Vec<Seam>){
 let mut b=Bld::new("Bassin");
 let mut seams=vec![];
 let pivot=|i:usize|t.bones[i].pivot;
 let neck=add(pivot(3),[0.,-0.09,0.]);
 let head=|x:f32,y:f32,z:f32|add(neck,[x*s.head*s.wide,y*s.head*s.height,z*s.head]);
 let r=|x:f32,y:f32,z:f32|[x*s.head*s.wide,y*s.head*s.height,z*s.head];
 b.ell(3,head(0.,0.52,0.),r(0.365,0.45,0.395));
 b.ell(3,head(0.,0.27,-0.086),r(0.308*s.jaw,0.298,0.319));
 b.ell(3,head(0.,0.30,-0.391),r(0.046,0.069,0.062));
 for x in [-1.,1.] {b.ell(3,head(x*0.349,0.38,0.),r(0.062,0.115,0.053));}
 b.seg(2,add(pivot(2),[0.,-0.18,0.]),add(neck,[0.,0.29,0.]),0.166*s.mass);
 let y=pivot(4)[1];
 let w=pivot(4)[0];
 let hip=pivot(10)[0];
 let h=pivot(1)[1];
 let m=s.mass;
 let cloth=if s.top==0 {1.} else {1.09*s.ease};
 let pants=if s.pants==0{1.}else{1.12*s.ease};
 let chest=(w-0.18)*cloth*(0.6+0.4*m);
 let waist=chest*0.79*s.waist;
 let torso=y-h;
 b.ell(1,[0.,y-0.29*torso,0.],[chest,0.53*torso,0.414*m*cloth]);
 b.ell(1,[0.,h+0.26*torso,0.],[waist,0.54*torso,0.33*m*cloth*s.waist]);
 if s.pants==0{b.ell(0,[0.,hip_y(t)-0.01*torso,0.],[hip+0.215*m,0.475*torso,0.35*m]);}
 else{b.ell(0,[0.,hip_y(t),0.],[hip+0.29*m*pants,0.437*torso,0.39*m*pants]);}
 for x in [-1.,1.]{
 b.ell_rot(1,[x*w*0.59,y-0.033,0.],[w*0.61,0.234*m.sqrt(),0.255*m],rot_z(-x*0.175));
 if s.pants!=0{
 let a=h-0.12;
 seams.push((0,vec![[x*0.26,a],[x*0.4,a-0.19],[x*0.68,a-0.26]]));
 }
 }
 if s.pants!=0{
 seams.push((0,vec![[-0.84,h-0.115],[0.,h-0.16],[0.84,h-0.115]]));
 seams.push((0,vec![[0.,h-0.16],[0.,h-0.55],[0.08,h-0.48],[0.08,h-0.16]]));
 }
 if s.top!=0{
 let a=y+0.21*torso;
 for x in [-1.,1.]{
 seams.push((1,vec![[x*w*0.96,y+0.18],[x*w*0.78,y-0.14],[x*w*0.79,y-0.45],[x*w*0.91,y-0.61]]));
 }
 seams.push((1,vec![[-0.27,a],[-0.19,y+0.02],[0.,y-0.055],[0.19,y+0.02],[0.27,a]]));
 let hem=h-0.04*torso;
 seams.push((1,vec![[-waist,hem],[0.,hem-0.055],[waist,hem]]));
 if s.top>=2{
 seams.push((1,vec![[0.,y-0.055],[0.,hem-0.055]]));
 for x in [-1.,1.]{
 seams.push((1,vec![[x*0.21,a],[x*0.39,y-0.12],[x*0.24,y-0.26],[0.,y-0.055]]));
 if s.top==3{
 seams.push((1,vec![[x*waist*0.87,h+0.39],[x*waist*0.4,h+0.16]]));
 seams.push((1,vec![[x*0.048,y-0.1],[x*0.048,hem]]));
 }else{
 seams.push((1,vec![[x*0.17,y-0.41],[x*0.48,y-0.41],[x*0.45,y-0.69],[x*0.31,y-0.76],[x*0.17,y-0.69],[x*0.17,y-0.41]]));
 }
 }
 if s.top==2{for j in 1..=5{let cy=y-torso*j as f32/5.5;
 seams.push((1,(0..=10).map(|i|{let a=i as f32*TAU/10.;[0.065+0.029*a.cos(),cy+0.029*a.sin()]}).collect()));}}
 }
 }
 for i in [4,7,10,13]{
 let arm=i<10;
 let x=pivot(i)[0].signum();
 let covered=if arm{s.top!=0}else{s.pants!=0};
 let end=if arm{s.sleeves}else{s.hem};
 let loose=if arm{cloth}else{pants};
 let radius=if arm{0.204*m}else{0.299*m.sqrt()};
 for k in 0..2{
 let j=i+k;
 let a=pivot(j);let z=pivot(j+1);
 let d=sub(z,a);
 let f=(end*2.-k as f32).clamp(0.,1.);
 let r=radius*if k==0{1.}else{0.77};
 let l=len(d);
 b.ell_rot(j,lerp(a,z,0.4),[r,l*0.50,r*1.07],frame_y(d,Z));
 b.ell_rot(j,lerp(a,z,0.76),[r*0.73,l*0.38,r*0.78],frame_y(d,Z));
 let f=if covered{f}else{0.};
 let rad=if f>0.{r*loose*1.06}else{0.001};
 if !arm&&k==0&&s.pants==0{
 // Bare legs: the side of the hip and the buttock, then the inside of the thigh up to the
 // crotch. They turn with the thigh, in the place of the trouser leg.
 let side=x*(a[0].abs()-0.02);
 b.ell_rot(j,[side,a[1]-0.15*l,0.055],[r*1.02,l*0.36,r*1.17],rot_z(x*0.05));
 b.ell_rot(j,[x*(a[0].abs()-0.7*r),a[1]-0.27*l,0.01],[r*0.66,l*0.27,r*0.86],rot_z(x*0.16));
 continue
 }
 b.ell_rot(j,lerp(a,z,f*0.43),[rad,l*f*0.49+rad*0.25,rad*1.06],frame_y(d,Z));
 b.ell_rot(j,lerp(a,z,f*0.8),[rad*0.87,l*f*0.36+rad*0.22,rad*0.94],frame_y(d,Z));
 if f>0. && end*2.<=k as f32+1.{
 let c=lerp(a,z,f*0.955);
 for delta in [0.,0.07]{seams.push((j,vec![[c[0]-rad,c[1]+delta],[c[0],c[1]+delta-0.032],[c[0]+rad,c[1]+delta]]));}
 }
 }
 let a=pivot(i+2);
 if arm{
 b.ell(i+2,add(a,[0.,-0.21,0.]),[0.103,0.325,0.148]);
 b.seg(i+2,a,add(a,[-x*0.105,-0.28,-0.15]),0.057);
 }else{
 b.ell(i+2,add(a,[0.,-0.15,-0.13]),[0.18*m,0.22,0.32]);
 b.ell(i+2,add(a,[0.,-0.245,-0.32]),[0.203*m,0.132,0.461]);
 }
 }
 (b.parts,seams)
}
fn hip_y(t:&Template)->f32{lerp(t.bones[10].pivot,t.bones[1].pivot,0.4)[1]}

// Project pattern lines onto the front surface of the corresponding posed limb.
pub(super) fn seams(out:&mut Vec<Stroke>,scene:&Scene,base:usize,t:&Template,o:&Object3D){
 let (parts,lines)=pattern(t,o.style);
 let g=o.global(&scene.cam);
 let sk=o.skeleton(t);
 for (bone,path) in lines{
 let tr=g.then(&sk[bone]);let dir=mv(&tr.m,Z);
 let mut pts=vec![];
 for pair in path.windows(2){
 for j in 0..=18{
 let f=j as f32/18.;
 let a=tr.apply([pair[0][0]*(1.-f)+pair[1][0]*f,pair[0][1]*(1.-f)+pair[1][1]*f,-4.]);
 let hit=parts.iter().enumerate().filter(|(_,p)|p.bone==bone || (bone<=1 && (p.bone<=1 || matches!(p.bone,4|7|10|13)))).filter_map(|(i,_)|{
 let wp=scene.parts[base+i];if !wp.active{return None}
 wp.ray(a,dir).map(|(d,q)|(d,q,i))
 }).min_by(|a,b|a.0.total_cmp(&b.0));
 if let Some((d,q,i))=hit{
 let p=add(a,mul(dir,d));
 pts.push(scene.see(p,scene.parts[base+i].faces(q,p,scene.eye)&&!scene.hidden(p,base+i)));
 }else{pts.push(([0.,0.],false));}
 }
 }
 push_runs(out,&pts,false,o.color,o.width*0.73);
 }
}
#[test]
fn studio_preview(){
 std::fs::create_dir_all("shots").unwrap();
 let mut sheet=image::RgbaImage::new(1200,880);
 for (i,id) in ["studio_adulte","studio_svelte","studio_fort","studio_junior","trex","raptor"].iter().enumerate(){
 let t=find(id).unwrap();
 let mut o=Object3D::new(t,[480.,270.],[40,36,49,255]);
 o.size=if i<4{405./(if i==3{5.9}else{8.})}else{104.};
 o.width=1.8;
 if i<4{assert_eq!(t.parts.len(),51);}
 let d=crate::model::Drawing{strokes:vec![],objects:vec![o]};
 let tile=crate::export::render_image(&d,&Camera::default(),960);
 let w=if i<4{300}else{600};
 let c=image::imageops::crop_imm(&tile,(960-w)/2,50,w,440).to_image();
 image::imageops::overlay(&mut sheet,&c,(i%4) as i64*w as i64,(i/4) as i64*440);
 }
 sheet.save("shots/studio.png").unwrap();
}

#[test]
fn editable_character_roundtrip(){
 let t=find("studio_fort").unwrap();
 let mut o=Object3D::new(t,[480.,270.],[20,20,20,255]);
 o.style.head=1.28;
 o.style.sleeves=0.36;
 o.set_joint(4,[0.1,0.4,0.8]);
 let saved=crate::library::bake(&o,"test","Test").unwrap();
 let copy=Object3D::new(&saved,o.pos,o.color);
 assert_eq!(copy,o);
 let cam=Camera::default();
 let before=strokes(&[copy],&cam);
 o.style.top=0;
 assert!(before!=strokes(&[o],&cam));
}

#[test]
fn jaws_open_independently(){
 for id in ["trex","raptor"]{
 let t=find(id).unwrap();
 let mut o=Object3D::new(t,[480.,270.],[0,0,0,255]);
 let i=t.jaw.unwrap();
 let p=t.parts.iter().rposition(|p|p.bone==i).unwrap();
 let cam=Camera::default();
 let open=o.pose(&cam).unwrap();
 o.face.mouth_open=0.;
 let shut=o.pose(&cam).unwrap();
 assert!(open[p].c[1]>shut[p].c[1]+4.);
 assert_eq!(open[0].c,shut[0].c);
 }
}

/// The hips of the mannequin, at rest and in the poses that show them most.
#[test]
#[ignore]
fn hips_picture(){
 let t=find("studio_adulte").unwrap();
 let mut sheet=image::RgbaImage::new(2000,1000);
 for (i,(yaw,l,r)) in [(0.,[0.;3],[0.;3]),(0.7,[0.;3],[0.;3]),(1.57,[0.;3],[0.;3]),(3.14,[0.;3],[0.;3]),(0.13,[0.,0.,0.45],[0.,0.,-0.45]),
  (0.,[0.;3],[0.;3]),(0.9,[-0.7,0.,0.],[0.5,0.,0.]),(1.57,[-0.7,0.,0.],[0.5,0.,0.]),(0.7,[-1.4,0.,0.2],[-1.4,0.,-0.2]),(0.5,[0.,0.,0.8],[0.;3])].into_iter().enumerate(){
  let mut o=Object3D::new(t,[480.,150.],[40,36,49,255]);
  o.size=100.;o.width=2.4;o.rot=[yaw,0.,0.];
  o.set_joint(10,l);o.set_joint(13,r);
  if i==5{
   let (views,link)=crate::transfer::draw(&o).unwrap();
   o.ink=views[0].iter().map(|l|l.iter().map(|p|link.model(0,*p)).collect()).collect();
   o.profile=views[1].clone();o.link=Some(link);
  }
  let d=crate::model::Drawing{strokes:vec![],objects:vec![o]};
  let tile=crate::export::render_image(&d,&Camera::default(),960);
  image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,280,20,400,500).to_image(),(i%5) as i64*400,(i/5) as i64*500);
 }
 sheet.save("shots/hanches.png").unwrap();
}
