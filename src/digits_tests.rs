use super::*;
use super::digits::{fold,folded,Digits};
use super::motion_tests::Screen;
use crate::anatomy::{far,slot,unslot,Anatomy,MOST,OWN,SLOTS};
use crate::obj3d::{len,sub};

fn sample(name:&str)->SketchPad{
    let mut p=SketchPad::blank();
    p.start_sheet(sheets().iter().position(|s|s.0==name).unwrap());
    p.loosen();p
}
fn named(p:&SketchPad,name:&str)->usize{p.anatomy.bones.iter().position(|b|b.name==name).unwrap_or_else(||panic!("{name}: {:?}",p.anatomy.bones.iter().map(|b|&b.name).collect::<Vec<_>>()))}
/// The robot with two hands, or the cat with its paws.
fn handed(name:&str,want:Digits)->SketchPad{
    let mut p=sample(name);
    p.digits=want;
    let ends:Vec<usize>=if name=="Chat"{["Patte avant","Patte arrière"].map(|n|named(&p,n)).to_vec()}else{["Main gauche","Main droite"].map(|n|named(&p,n)).to_vec()};
    for h in ends{p.give_digits(h);assert!(p.message.is_empty(),"{}",p.message);p.draw_digits(h);}
    p
}
#[test]
#[ignore]
fn hands_picture(){
    let mut sheet=image::RgbaImage::new(2000,1600);
    for (row,(name,want)) in [("Automate",Digits{fingers:4,bones:3,thumb:true,other:false}),("Automate",Digits{fingers:4,bones:2,thumb:true,other:true}),("Chat",Digits{fingers:3,bones:2,thumb:false,other:false}),("Chat",Digits{fingers:3,bones:2,thumb:true,other:false})].into_iter().enumerate(){
        let mut p=handed(name,want);
        let base=p.object().unwrap();
        for (k,(much,yaw,near)) in [(0.,0.,false),(0.,0.,true),(0.5,0.,true),(1.,0.,true),(0.7,0.7,true)].into_iter().enumerate(){
            let mut o=base.clone();
            o.size=if near{120.}else{42.};o.width=2.;o.rot=[yaw,0.,0.];o.pos=[480.,270.];
            for h in o.anatomy.hands(){for f in 0..if o.anatomy.bones[h].both{2}else{1}{fold(&mut o,h,f,much);}}
            if near{
                // Around the first hand.
                let j=slot(o.anatomy.hands()[0]);
                let at=o.joint_handles(&obj3d::Camera::default()).iter().find(|h|h.0==j).unwrap().2;
                o.pos=[960.-at[0],540.-at[1]];
            }
            let im=crate::export::render_image(&crate::model::Drawing{strokes:vec![],objects:vec![o]},&obj3d::Camera::default(),960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&im,280,70,400,400).to_image(),(k*400) as i64,(row*400) as i64);
        }
    }
    sheet.save("shots/doigts.png").unwrap();
}
/// All the settings: as many bones as asked, inside the page, on their own numbers.
#[test]
fn as_many_fingers_as_asked(){
    for name in ["Automate","Chat"]{
        let p=sample(name);
        let hand=named(&p,if name=="Chat"{"Patte avant"}else{"Main droite"});
        for fingers in 1..=8{for bones in 1..=3{for thumb in [false,true]{for other in [false,true]{
            let mut a=p.anatomy.clone();
            let before=a.bones.len();
            let want=Digits{fingers,bones,thumb,other};
            assert!(a.set_digits(hand,&want,p.side.is_some(),150.));
            assert_eq!(a.bones.len()-before,want.count());
            assert_eq!(want.count(),fingers*bones+if thumb{bones.min(2)}else{0});
            assert!(a.free()&&a.digits(hand).len()==fingers+thumb as usize&&a.hands()==[hand]);
            assert_eq!(a.bones[..before],p.anatomy.bones[..],"the rest does not change");
            for q in &a.points{assert!((2. ..=298.).contains(&q[0])&&(2. ..=318.).contains(&q[1]),"{q:?}");}
            // Made again: in place of the first ones; then removed.
            assert!(a.set_digits(hand,&Digits{fingers:2,bones:1,thumb:false,other:false},p.side.is_some(),150.));
            assert_eq!(a.bones.len(),before+2);
            a.drop_digits(hand);
            assert_eq!(a,p.anatomy);
        }}}}
        // Not in the middle of a limb.
        let mut a=p.anatomy.clone();
        assert!(!a.set_digits(a.bones[hand].on,&Digits::default(),true,150.));
    }
}
/// Many bones: each joint has a number of its own, the first ones keep theirs.
#[test]
fn joints_have_their_own_numbers(){
    let mut seen=std::collections::BTreeSet::new();
    for b in 0..MOST{for (j,f) in [(slot(b),false),(far(b),true)]{
        assert!(j<SLOTS&&seen.insert(j)&&unslot(j)==Some((b,f)),"{b} {j}");
        assert!(b<16&&!f||j>=crate::solid::pieces::BONES,"{b} {j}");
    }}
    assert_eq!((slot(15),slot(16),slot(31),far(0),far(31)),(15,64,79,80,111));
    // Four full hands fit; beyond, it says so and nothing changes.
    let mut p=sample("Automate");
    p.digits=Digits{fingers:8,bones:3,thumb:true,other:false};
    for n in ["Main gauche","Main droite","Pied gauche","Pied droit"]{let h=named(&p,n);p.give_digits(h);}
    assert_eq!(p.anatomy.bones.len(),16+4*26);
    let before=p.anatomy.clone();
    let h=named(&p,"Tête");p.give_digits(h);
    assert!(p.anatomy==before&&p.message.contains("au plus"));
}
/// The fingers close together on each flank, the thumb the other way, and open again.
#[test]
fn a_hand_closes(){
    let cam=obj3d::Camera::default();
    for (name,hand) in [("Automate","Main gauche"),("Automate","Main droite"),("Chat","Patte avant")]{for other in [false,true]{for bones in 1..=3{
        let mut p=handed(name,Digits{fingers:4,bones,thumb:true,other});
        let h=named(&p,hand);
        let o=p.object().unwrap();
        let s=crate::solid::build(&o).unwrap();
        let tips=|o:&Object3D,flank:usize|->Vec<obj3d::V3>{
            let s=crate::solid::build(o).unwrap();
            o.anatomy.digits(h).iter().map(|d|{let b=d[d.len()-1];s.bone(o,&cam,if flank==1{far(b)}else{slot(b)}).unwrap().1}).collect()
        };
        for flank in 0..if o.anatomy.bones[h].both{2}else{1}{
            let mut q=o.clone();
            for v in [0.3,1.,-0.2,0.]{
                fold(&mut q,h,flank,v);
                assert!((folded(&q,h,flank)-v).abs()<0.01,"{name} {v}: {}",folded(&q,h,flank));
            }
            assert_eq!(tips(&q,flank),tips(&o,flank));
            fold(&mut q,h,flank,0.5);
            let (a,b)=(tips(&o,flank),tips(&q,flank));
            for k in 0..5{assert!(len(sub(a[k],b[k]))>1.,"{name} finger {k}");}
            // The tip of the thumb and those of the fingers come closer to one another.
            let mean=|v:&Vec<obj3d::V3>|obj3d::mul(v[..4].iter().fold([0.;3],|a,b|obj3d::add(a,*b)),0.25);
            assert!(len(sub(mean(&b),b[4]))<len(sub(mean(&a),a[4])),"{name} {hand} {other} {bones}");
            if o.anatomy.bones[h].both{
                // From the side, they turn in the page, one way and the other.
                let turn=|k:usize|{let d=&o.anatomy.digits(h)[k];q.joint(if flank==1{far(d[0])}else{slot(d[0])})[2]};
                for k in 0..4{assert!(turn(k)*turn(4)<0.);}
                // The other flank stays open.
                assert_eq!(tips(&q,1-flank),tips(&o,1-flank));
            }
        }
        // The drawn fingers are volumes that go with their own bones.
        let digits=o.anatomy.digits(h);
        for d in &digits{assert!(s.parts.iter().any(|q|d.iter().all(|&b|q.mask.has(slot(b)))),"{name} {bones} {d:?}");}
    }}}
}
/// With the pointer: a ready-made skeleton, its hand is chosen, the fingers are added and removed.
#[test]
fn fingers_are_added_with_the_mouse(){
    let _shelf=crate::library::SHELF.lock().unwrap_or_else(|e|e.into_inner());
    let mut app=super::motion_tests::app(vec![vec![]]);
    let mut p=SketchPad::blank();p.start_sheet(sheets().iter().position(|s|s.0=="Automate").unwrap());
    app.pad=Some(p);
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,2000.);s.play(&mut app,vec![]);
    s.click(&mut app,"✋ Ajouter des doigts");
    assert!(app.pad.as_ref().unwrap().anatomy.kind==OWN&&app.pad.as_ref().unwrap().message.contains("dernier os"));
    let page=|s:&Screen,p:[f32;2]|{
        let r=Rect::from_min_max(Pos2::new(220.,s.texts.iter().find(|t|t.0=="Atelier d’objets").unwrap().1.max.y+10.),Pos2::new(s.size.x,s.size.y));
        r.center()+Vec2::new(p[0]-150.,p[1]-160.)*((r.height()-20.)/320.)
    };
    let there=|s:&Screen,t:&str|s.texts.iter().any(|v|v.0==t);
    let middle=|a:&App,n:&str|{let p=a.pad.as_ref().unwrap();let [u,v]=p.anatomy.ends(named(p,n));[(u[0]+v[0])*0.5,(u[1]+v[1])*0.5]};
    // A bone in the middle of a limb has no fingers.
    let at=page(&s,middle(&app,"Avant-bras gauche"));s.drag(&mut app,at,Vec2::ZERO);
    assert!(!there(&s,"✋ Ajouter les doigts"));
    let at=page(&s,middle(&app,"Main gauche"));s.drag(&mut app,at,Vec2::ZERO);
    assert!(there(&s,"✋ Ajouter les doigts"));
    s.click(&mut app,"Avec un pouce");
    s.click(&mut app,"✋ Ajouter les doigts");
    let count=|a:&App|a.pad.as_ref().unwrap().anatomy.bones.len();
    assert_eq!(count(&app),16+4*2+2);
    // A finger that is chosen still shows the settings of its hand.
    let at=page(&s,middle(&app,"Main gauche · doigt 2.2"));s.drag(&mut app,at,Vec2::ZERO);
    assert!(there(&s,"Refaire les doigts"));
    let lines=app.pad.as_ref().unwrap().views[0].len();
    s.click(&mut app,"✏ Dessiner ces doigts");
    assert_eq!(app.pad.as_ref().unwrap().views[0].len(),lines+5);
    s.click(&mut app,"Calculer la 3D");
    assert!(there(&s,"Doigts")&&there(&s,"Main gauche"));
    let pad=app.pad.as_mut().unwrap();pad.tab=0;pad.preview=None;pad.tool=2;s.play(&mut app,vec![]);
    s.click(&mut app,"🗑 Retirer les doigts");
    assert_eq!(count(&app),16);
    s.click(&mut app,"Annuler");
    assert_eq!(count(&app),26);
}
/// Kept in a file; a model already in the film keeps its pose when it gets fingers.
#[test]
fn fingers_are_kept(){
    let mut p=sample("Automate");
    let plain=p.object().unwrap();
    let mut posed=plain.clone();posed.set_joint(4,[0.,0.,0.5]);
    p.digits=Digits{fingers:5,bones:3,thumb:false,other:false};
    let h=named(&p,"Main gauche");p.give_digits(h);
    let mut o=p.object().unwrap();
    crate::motion::wear(&mut posed,&o);
    assert!(posed.joint(4)==[0.,0.,0.5]&&posed.anatomy.hands()==[h]);
    fold(&mut o,h,0,0.8);
    let back:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
    assert!((folded(&back,h,0)-0.8).abs()<0.01&&back.anatomy==o.anatomy);
    // Half way between open and closed, from one case to the next.
    let mid=crate::motion::between(&p.object().unwrap(),&o,0.5,0.);
    assert!((folded(&mid,h,0)-0.4).abs()<0.05,"{}",folded(&mid,h,0));
    let mut again=SketchPad::blank();
    assert!(again.open(&back,None)&&again.anatomy.hands()==[h]&&again.anatomy.digits(h).len()==5);
    // Skeletons from before have no fingers, and say nothing about them.
    assert!(!serde_json::to_string(&plain).unwrap().contains("fold\""));
    let a:Anatomy=serde_json::from_str(r#"{"kind":5,"points":[[0,0],[0,9]],"bones":[{"name":"Os","from":0,"to":1,"on":0,"both":false}]}"#).unwrap();
    assert!(a.free()&&a.hands().is_empty()&&a.extremity(0));
}
