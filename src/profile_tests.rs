// Models drawn from the side: both flanks, both eyes, and the optional front view.
use crate::anatomy::{quadruped,tube,Anatomy};
use crate::obj3d::*;
use crate::sketch::{fit,Lines};
use crate::solid::{build,profile::{self,FromSide}};

fn oval(x:f32,y:f32,w:f32,h:f32)->Vec<[f32;2]>{
    (0..=48).map(|k|{let a=k as f32*std::f32::consts::TAU/48.;[x+w*a.cos(),y+h*a.sin()]}).collect()
}
/// A dog in separate shapes, each leg drawn once.
pub(crate) fn dog()->[Lines;2]{
    let side=vec![
        oval(140.,150.,78.,34.),oval(232.,92.,31.,27.),oval(264.,101.,17.,11.),
        tube(&[[196.,138.],[222.,104.]],15.),
        tube(&[[66.,140.],[40.,118.],[28.,88.]],6.),
        tube(&[[195.,155.],[192.,215.],[190.,278.],[206.,286.]],11.),
        tube(&[[88.,158.],[78.,214.],[84.,278.],[100.,286.]],12.),
        vec![[214.,74.],[208.,46.],[222.,40.],[232.,66.],[214.,74.]],
        oval(243.,86.,4.5,5.5),
        vec![[262.,107.],[276.,107.]],
    ];
    let front=vec![
        oval(150.,150.,36.,34.),oval(150.,92.,27.,27.),oval(150.,102.,12.,11.),
        tube(&[[128.,160.],[122.,215.],[121.,284.]],11.),tube(&[[172.,160.],[178.,215.],[179.,284.]],11.),
        vec![[128.,74.],[118.,44.],[132.,42.],[142.,66.],[128.,74.]],vec![[172.,74.],[182.,44.],[168.,42.],[158.,66.],[172.,74.]],
    ];
    [side,front]
}
fn model(lines:&Lines,kind:usize)->Object3D{
    let mut o=fit(lines).unwrap();
    o.side=Some(FromSide::default());
    o.anatomy=Anatomy::profile(kind).normalized(lines);
    profile::mirror_skeleton(&mut o);
    o
}
fn width(o:&Object3D)->f32{build(o).unwrap().parts.iter().flat_map(|p|&p.verts).map(|v|v[2].abs()).fold(0.,f32::max)*2.}

#[test]
fn a_profile_makes_both_flanks(){
    let [side,front]=dog();
    let eye=8;
    for kind in [0,2]{
        let o=model(&side,kind);
        let s=build(&o).unwrap();
        // Body, head, muzzle, neck and tail once; two legs and one ear twice.
        assert_eq!(s.parts.len(),5+2*3,"{kind}");
        let of=|line:usize|s.parts.iter().filter(|p|p.piece==crate::paint::LINE+line as u32).count();
        assert_eq!((0..8).map(of).collect::<Vec<_>>(),[1,1,1,1,1,2,2,2],"{kind}");
        // Everything is the same on both sides.
        for sign in [-1.,1.]{
            let far=s.parts.iter().flat_map(|p|&p.verts).map(|v|v[2]*sign).fold(0.,f32::max);
            assert!((far-width(&o)*0.5).abs()<0.01);
        }
        let eyes:Vec<f32>=s.details.iter().filter(|l|l.len()>20&&(l[0].0[0]-o.ink[eye][0][0]).abs()<0.01).map(|l|l[0].0[2]).collect();
        assert!(eyes.len()==2&&eyes[0]*eyes[1]<0.,"{eyes:?}");
    }
    // The four legs of the example are the two flanks, not eight legs.
    let q=quadruped();
    let o=model(&q,2);
    let s=build(&o).unwrap();
    assert_eq!(s.parts.len(),6);
    assert_eq!(profile::once(&o),[false;2]);
    assert_eq!(build(&model(&q,0)).unwrap().parts.len(),6);
    // Four-legged sketches made before get their second eye without being opened again.
    let mut old=fit(&q).unwrap();
    old.anatomy=Anatomy::preset(2).normalized(&q);
    assert!(old.sideways()&&build(&old).unwrap().parts.len()==6);

    // The front view gives the widths.
    let mut o=model(&side,2);
    let alone=width(&o);
    o.profile=front.clone();
    let with=width(&o);
    let want=(36.*2.)/(front.iter().flatten().map(|p|p[1]).fold(0.,f32::max)-42.)*7.65;
    let body=&build(&o).unwrap().parts[0];
    let wide=body.verts.iter().map(|v|v[2].abs()).fold(0.,f32::max)*2.;
    assert!((wide-want).abs()<0.25,"{alone} {with} {wide} {want}");
    for l in &mut o.profile{for p in l{p[0]=150.+(p[0]-150.)*0.5;}}
    assert!(width(&o)<with*0.65);
    o.profile_strength=Some(0.);
    assert!((width(&o)-alone).abs()<0.01);

    // Each choice of the person is respected.
    let mut o=model(&side,2);
    o.side.as_mut().unwrap().set(7,profile::MIDDLE);
    assert_eq!(build(&o).unwrap().parts.len(),10);
    o.side.as_mut().unwrap().set(7,profile::DETAIL);
    assert_eq!(build(&o).unwrap().parts.len(),9);
    o.side.as_mut().unwrap().set(4,profile::BOTH);
    assert_eq!(build(&o).unwrap().parts.len(),10);
}

#[test]
fn each_leg_bends_alone(){
    let [side,_]=dog();
    let mut o=model(&side,2);
    let cam=Camera::default();
    let s=build(&o).unwrap();
    let rest=s.pose(&o,&cam).unwrap();
    o.set_joint(7,[0.,0.,0.6]);
    let bent=s.pose(&o,&cam).unwrap();
    let mut at=0;
    for p in &s.parts{
        let n=p.verts.len();
        let most=(at..at+n).map(|i|len(sub(rest[i],bent[i]))).fold(0.,f32::max);
        let far_front=p.piece==crate::paint::LINE+5&&p.axis[0][2]>0.;
        assert!(if far_front{most>8.}else{most<0.01},"{} {most}",p.piece);
        at+=n;
    }
    let copy:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
    assert_eq!(copy,o);
}

#[test]
fn profile_pictures(){
    let [side,front]=dog();
    let mut with=model(&side,2);with.profile=front;
    let list=[model(&side,2),with,model(&quadruped(),2)];
    let cam=Camera::default();
    let mut sheet=image::RgbaImage::new(1840,1230);
    for (r,o) in list.iter().enumerate(){
        for (i,yaw) in [0.,0.6,1.5708,2.4].into_iter().enumerate(){
            let mut o=o.clone();o.rot=[yaw,if i==1{0.25}else{0.},0.];o.size=48.;
            if i==3{o.set_joint(3,[0.3,0.,0.3]);o.set_joint(4,[0.,0.,0.5]);}
            let d=crate::model::Drawing{strokes:vec![],objects:vec![o]};
            let tile=crate::export::render_image(&d,&cam,960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,250,65,460,410).to_image(),i as i64*460,r as i64*410);
        }
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/profile-first.png").unwrap();
}

/// Turning the head moves it, whether it was drawn apart or in one line with the body.
#[test]
fn the_head_turns_alone(){
    let cam=Camera::default();
    for (lines,name) in [(dog()[0].clone(),"apart"),(quadruped(),"in one line")]{
        let mut o=model(&lines,2);
        let rest=crate::paint::placed(&o,&cam).unwrap();
        o.set_joint(3,[0.,0.,0.4]);
        let turned=crate::paint::placed(&o,&cam).unwrap();
        let right=rest.iter().map(|p|p[0]).fold(f32::MIN,f32::max);
        let left=rest.iter().map(|p|p[0]).fold(f32::MAX,f32::min);
        let far=|keep:&dyn Fn(f32)->bool|rest.iter().zip(&turned).filter(|(a,_)|keep(a[0])).map(|(a,b)|(a[0]-b[0]).hypot(a[1]-b[1])).fold(0.,f32::max);
        assert!(far(&|x|x>right-15.)>5.,"{name}: the nose stays");
        assert!(far(&|x|x<left+(right-left)*0.45)<1.,"{name}: the tail moves");
    }
}

/// An animal traced in one line around the skeleton, with a single front and hind leg.
pub(crate) fn traced()->Lines{
    let p=|v:&[[f32;2]]|{let mut l=vec![];for w in v.windows(2){for k in 0..6{let f=k as f32/6.;l.push([w[0][0]+(w[1][0]-w[0][0])*f,w[0][1]+(w[1][1]-w[0][1])*f]);}}l.push(v[0]);l};
    vec![
        p(&[[48.,132.],[90.,120.],[150.,130.],[196.,112.],[216.,84.],[226.,48.],[238.,60.],[262.,62.],[290.,80.],[286.,98.],[250.,106.],[236.,140.],
            [226.,180.],[214.,222.],[226.,272.],[242.,284.],[238.,296.],[208.,296.],[190.,222.],[194.,184.],[150.,182.],[104.,188.],
            [114.,220.],[98.,272.],[110.,286.],[108.,298.],[76.,298.],[72.,280.],[88.,222.],[60.,186.],[44.,164.],[48.,132.]]),
        oval(252.,76.,4.,5.),
    ]
}
#[test]
fn an_animal_traced_in_one_line_gets_its_other_legs(){
    let lines=traced();
    let mut sheet=image::RgbaImage::from_pixel(1840,410,image::Rgba([255;4]));
    for kind in [0,2]{
        let mut o=model(&lines,kind);
        let s=build(&o).unwrap();
        assert_eq!(s.parts.len(),5,"body and four legs ({kind})");
        assert_eq!(s.details.len(),2,"two eyes");
        assert_eq!(profile::once(&o),[true;2]);
        assert!(!profile::twins(&o,[-0.2,0.1]).is_empty());
        if kind==0{continue}
        // One front leg bends alone.
        let rest=s.pose(&o,&Camera::default()).unwrap();
        o.set_joint(4,[0.,0.,0.6]);
        let bent=s.pose(&o,&Camera::default()).unwrap();
        let mut from=0;
        let moved:Vec<bool>=s.parts.iter().map(|p|{let r=from..from+p.verts.len();from=r.end;r.into_iter().any(|i|len(sub(rest[i],bent[i]))>9.)}).collect();
        assert_eq!(moved.iter().filter(|m|**m).count(),1,"{moved:?}");
        for (i,yaw) in [0.,0.6,1.57,2.4].into_iter().enumerate(){
            o.rot=[yaw,0.,0.];o.size=46.;
            let d=crate::model::Drawing{strokes:vec![],objects:vec![o.clone()]};
            let tile=crate::export::render_image(&d,&Camera::default(),960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,250,65,460,410).to_image(),i as i64*460,0);
        }
    }
    sheet.save("shots/traced.png").unwrap();
    // Asked to be in the middle, it stays whole.
    let mut o=model(&lines,2);
    o.side.as_mut().unwrap().set(0,profile::MIDDLE);
    assert_eq!(build(&o).unwrap().parts.len(),1);
}
