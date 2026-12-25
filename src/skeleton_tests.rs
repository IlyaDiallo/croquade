use super::*;
use super::motion_tests::Screen;
use crate::anatomy::{ant,far,slot,Anatomy,INSECT,OWN};
use crate::solid::dist;

fn pad(lines:crate::sketch::Lines,kind:usize,side:bool)->SketchPad{let mut p=SketchPad::blank();p.start([lines,vec![]],kind,side);p}
fn above()->crate::sketch::Lines{
    use crate::anatomy::tube;
    let oval=|x:f32,y:f32,w:f32,h:f32|(0..=32).map(|k|{let t=k as f32*std::f32::consts::TAU/32.;[x+w*t.cos(),y+h*t.sin()]}).collect::<Vec<_>>();
    let mut v=vec![oval(150.,226.,34.,56.),oval(150.,142.,26.,36.),oval(150.,86.,24.,24.)];
    for s in [-1.,1.]{for l in [vec![[14.,120.],[58.,88.],[92.,52.]],vec![[14.,142.],[68.,140.],[112.,156.]],vec![[14.,162.],[60.,192.],[92.,248.]],vec![[8.,70.],[40.,24.]]]{
        v.push(tube(&l.iter().map(|p:&[f32;2]|[150.+p[0]*s,p[1]]).collect::<Vec<_>>(),4.));
    }}
    v
}
#[test]
#[ignore]
fn insects_picture(){
    let mut sheet=image::RgbaImage::new(2000,1200);
    for (row,(lines,side)) in [(ant(),true),(above(),false)].into_iter().enumerate(){
        let mut p=pad(lines,INSECT,side);
        let mut o=p.object().unwrap();
        if row==1{o.paint.fill(crate::paint::LINE,None,Some([200,120,60,255]),None);}
        let legs:Vec<usize>=o.joint_names().iter().filter(|n|n.1.starts_with("Cuisse")).map(|n|n.0).collect();
        for k in 0..10{
            let mut o=o.clone();
            o.pos=[480.,270.];o.size=34.;o.width=2.;o.rot=[[0.,0.6,1.3,0.,0.6][k%5],if k%5==4{-0.7}else{0.},0.];
            if k>=5||k%5==3{for (i,l) in legs.iter().enumerate(){o.set_joint(*l,[0.,0.,if i%2==0{0.4}else{-0.4}]);}}
            if k>=5{let h=o.anatomy.skull().unwrap();o.set_joint(slot(h),[0.,0.,0.5]);o.set_joint(slot(2),[0.,0.,-0.4]);}
            let im=crate::export::render_image(&crate::model::Drawing{strokes:vec![],objects:vec![o]},&obj3d::Camera::default(),960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&im,280,120,400,300).to_image(),(k%5*400) as i64,((row*2+k/5)*300) as i64);
        }
    }
    sheet.save("shots/insectes.png").unwrap();
}
/// Each leg of an insect drawn once is found on both flanks, and each one moves alone.
#[test]
fn an_insect_has_six_legs(){
    let mut p=pad(ant(),INSECT,true);
    let o=p.object().unwrap();
    let s=crate::solid::build(&o).unwrap();
    let cam=obj3d::Camera::default();
    let flat=|o:&Object3D|crate::solid::build(o).unwrap().pose(o,&cam).unwrap();
    let rest=flat(&o);
    // Which volume each vertex is in.
    let owner:Vec<usize>=s.parts.iter().enumerate().flat_map(|(k,p)|std::iter::repeat_n(k,p.verts.len())).collect();
    let moved=|j:usize|{
        let mut o=o.clone();o.set_joint(j,[0.,0.,0.6]);
        let now=flat(&o);
        let mut v:Vec<usize>=owner.iter().zip(rest.iter().zip(&now)).filter(|(_,(a,b))|obj3d::len(obj3d::sub(**a,**b))>1.).map(|v|*v.0).collect();
        v.dedup();v
    };
    let mut seen=std::collections::BTreeSet::new();
    for (i,b) in o.anatomy.bones.iter().enumerate().filter(|b|b.1.name.starts_with("Cuisse")){
        for j in [slot(i),far(i)]{
            let m=moved(j);
            assert_eq!(m.len(),1,"{} {j}: {m:?}",b.name);
            let z=s.parts[m[0]].axis[16][2];
            assert!(if j==slot(i){z< -0.1}else{z>0.1},"{} {j} at {z}",b.name);
            assert!(seen.insert(m[0]));
        }
    }
    assert_eq!(seen.len(),6);
    // The head takes both antennae; the abdomen goes alone.
    assert_eq!(moved(slot(1)).len(),3);
    assert_eq!(moved(slot(2)).len(),1);
    // Every joint shows in the case, and can be turned there.
    let handles=o.joint_handles(&cam);
    assert_eq!(handles.len(),o.anatomy.joints().len());
    let mut q=o.clone();
    q.rotate_joint_on_screen(far(8),0.3,&cam);
    assert!(q.joint(far(8))[2].abs()>0.2&&q!=o);
}
/// From above, in the plane of the sheet, and drawn in one single line too.
#[test]
fn an_insect_from_above_moves_its_legs(){
    let cam=obj3d::Camera::default();
    for lines in [above(),vec![above()[1].clone()]]{
        let whole=lines.len()>1;
        let mut p=pad(lines,INSECT,false);
        let o=p.object().unwrap();
        assert_eq!(o.anatomy.bones.len(),17);
        assert!(o.anatomy.bones.iter().all(|b|!b.both));
        let before=obj3d::strokes(std::slice::from_ref(&o),&cam).to_vec();
        assert!(!before.is_empty());
        let leg=o.anatomy.bones.iter().position(|b|b.name=="Cuisse avant gauche").unwrap();
        let mut q=o.clone();q.rotate_joint_on_screen(slot(leg),0.4,&cam);
        let after=obj3d::strokes(std::slice::from_ref(&q),&cam).to_vec();
        assert!(!after.is_empty()&&after.iter().flat_map(|s|&s.pts).flatten().all(|v|v.is_finite()));
        if whole{assert!(before!=after);}
    }
}
/// Bones are added, named, doubled, removed; nothing else changes number.
#[test]
fn bones_come_and_go(){
    let mut a=Anatomy::seed([20.,20.,280.,300.],true);
    let leg=a.grow(0,Err([100.,150.]),[100.,220.]).unwrap();
    let foot=a.grow(leg,Ok(a.bones[leg].to),[120.,230.]).unwrap();
    let head=a.grow(0,Ok(a.bones[0].to),[250.,100.]).unwrap();
    a.double(leg,true);
    assert!(a.bones[foot].both&&!a.bones[head].both&&a.free()&&a.active());
    assert_eq!(a.joints().len(),5);
    assert_eq!(a.limbs(),vec![vec![leg,foot]]);
    // A foot on both flanks cannot hang from a leg that is in the middle.
    a.double(foot,false);
    assert!(!a.bones[leg].both);
    a.cut(leg);
    assert_eq!(a.bones.len(),2);
    assert!(a.free()&&a.bones[1].on==0&&a.points.len()==3);
    a.cut(0);assert_eq!(a.bones.len(),2,"the main bone stays");
    while a.grow(1,Err([10.,10.]),[20.,20.]).is_some(){}
    assert_eq!(a.bones.len(),crate::anatomy::MOST);
    // A file from before has no bones of its own.
    let old:Anatomy=serde_json::from_str(r#"{"kind":2,"points":[]}"#).unwrap();
    assert!(old.bones.is_empty()&&!serde_json::to_string(&old).unwrap().contains("bones"));
}
/// With the pointer: a skeleton made from nothing, kept, and used on another drawing.
#[test]
fn a_skeleton_is_made_by_hand(){
    let _shelf=crate::library::SHELF.lock().unwrap_or_else(|e|e.into_inner());
    let _=std::fs::remove_file(crate::library::dir().with_file_name("Squelettes").join("Essai.json"));
    let mut app=super::motion_tests::app(vec![vec![]]);
    app.pad=Some(pad(ant(),0,true));
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,1600.);s.play(&mut app,vec![]);
    let get=|a:&App|a.pad.as_ref().unwrap().anatomy.clone();
    s.click(&mut app,"✚ Créer un squelette");
    let a=get(&app);
    assert!(a.kind==OWN&&a.bones.len()==1&&app.pad.as_ref().unwrap().tool==2);
    // Where a point of the page is on the screen.
    let page=|s:&Screen,p:[f32;2]|{
        let r=Rect::from_min_max(Pos2::new(220.,s.texts.iter().find(|t|t.0=="Atelier d’objets").unwrap().1.max.y+10.),Pos2::new(s.size.x,s.size.y));
        r.center()+Vec2::new(p[0]-150.,p[1]-160.)*((r.height()-20.)/320.)
    };
    let [from,to]=a.ends(0);
    // A head from the end of the body, then a leg from the middle of it.
    let (u,v)=(page(&s,to),page(&s,[240.,140.]));s.drag(&mut app,u,v-u);
    let (u,v)=(page(&s,[(from[0]+to[0])*0.5,(from[1]+to[1])*0.5]),page(&s,[150.,250.]));s.drag(&mut app,u,v-u);
    let a=get(&app);
    assert_eq!(a.bones.len(),3);
    assert!(a.bones[1].from==a.bones[0].to&&!a.bones[1].both,"{a:?}");
    assert!(a.bones[2].on==0&&a.bones[2].both,"what goes down is a leg: {a:?}");
    assert!(dist(a.ends(2)[1],[150.,250.])<6.,"{a:?}");
    // A joint is moved, with both bones that meet there.
    s.click(&mut app,"Déplacer les points");
    let (u,v)=(page(&s,a.ends(0)[1]),page(&s,[190.,150.]));s.drag(&mut app,u,v-u);
    let b=get(&app);
    assert!(b.bones.len()==3&&b.ends(0)[1]==b.ends(1)[0]&&dist(b.ends(1)[0],[190.,150.])<6.,"{b:?}");
    // It works on the model.
    let o=app.pad.as_mut().unwrap().object().unwrap();
    assert_eq!(o.joint_handles(&obj3d::Camera::default()).len(),3);
    // Kept, then chosen for another drawing.
    app.pad.as_mut().unwrap().anatomy.bones[1].name="Tête".into();
    let p=app.pad.as_mut().unwrap();p.keep_named("Essai");assert!(p.message.contains("gardé"),"{}",p.message);
    app.pad=Some(pad(vec![],0,true));
    s.play(&mut app,vec![]);
    s.click(&mut app,"Essai");
    let c=get(&app);
    assert!(c.alike(&b)&&c.skull()==Some(1)&&c.kind==OWN);
    // Removing the leg, then going back.
    app.pad.as_mut().unwrap().bench.picked=Some(2);s.play(&mut app,vec![]);
    s.click(&mut app,"🗑 Supprimer cet os");
    assert_eq!(get(&app).bones.len(),2);
    s.click(&mut app,"Annuler");
    assert_eq!(get(&app).bones.len(),3);
    std::fs::remove_file(crate::library::dir().with_file_name("Squelettes").join("Essai.json")).unwrap();
}
/// A model with bones of its own: saved, read again, opened, moved from one image to the next.
#[test]
fn free_bones_are_kept_everywhere(){
    let mut p=pad(ant(),INSECT,true);
    let mut a=p.object().unwrap();a.pos=[400.,300.];
    let mut b=a.clone();b.set_joint(far(8),[0.,0.,0.8]);
    assert!(crate::motion::between(&a,&b,0.5,0.).joint(far(8))[2]>0.3);
    let app=super::motion_tests::app(vec![vec![a.clone()],vec![b.clone()]]);
    let light=crate::motion::fold(&app.project);
    let mut back:Project=serde_json::from_str(&serde_json::to_string(&light).unwrap()).unwrap();
    crate::motion::unfold(&mut back).unwrap();
    let read=&back.panels[1].sketch.objects[0];
    assert!(read.anatomy==b.anatomy&&read.joint(far(8))==b.joint(far(8)));
    let mut again=SketchPad::blank();
    assert!(again.open(&b,None));
    let c=again.object().unwrap();
    assert!(c.anatomy.alike(&a.anatomy)&&c.anatomy.points.iter().zip(&a.anatomy.points).all(|(p,q)|dist(*p,*q)<0.01));
    // A new look keeps the pose, unless the bones changed.
    let mut same=a.clone();same.roundness=0.3;
    let mut w=b.clone();crate::motion::wear(&mut w,&same);
    assert_eq!(w.joint(far(8)),b.joint(far(8)));
    let mut less=a.clone();less.anatomy.cut(5);
    let mut w=b.clone();crate::motion::wear(&mut w,&less);
    assert!(w.joints.iter().all(|j|*j==[0.;3]));
    // The mouth and the added parts find the head and the back.
    p.add_mouth(true);
    let line=p.mouth.as_ref().unwrap().line.clone();
    assert!(line[0][0]>235.,"{line:?}");
    p.add_part(crate::solid::pieces::WING,crate::solid::pieces::ABOVE);
    let pieces=crate::solid::pieces::WING;
    p.side.as_mut().unwrap().pieces[0].lines=crate::solid::pieces::Piece::sample(pieces).unwrap();
    p.folded=false;
    let o=p.object().unwrap();
    let s=crate::solid::build(&o).unwrap();
    assert!(s.extra.iter().any(|e|e.0==crate::solid::pieces::FIRST&&e.1==0));
    assert_eq!(o.joint_handles(&obj3d::Camera::default()).len(),o.anatomy.joints().len()+6);
}
/// The examples of the workshop, and nothing else.
#[test]
fn only_four_examples(){
    let _shelf=crate::library::SHELF.lock().unwrap_or_else(|e|e.into_inner());
    let mut app=super::motion_tests::app(vec![vec![]]);
    app.pad=Some(SketchPad::blank());app.pad.as_mut().unwrap().tab=GALLERY;
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,1600.);s.play(&mut app,vec![]);
    let there=|s:&Screen,t:&str|s.texts.iter().any(|v|v.0==t);
    for t in ["Chat","Oiseau","Automate","Feuille blanche : profil"]{assert!(there(&s,t),"{t}");}
    for t in ["Mannequin","Dinosaures","T. rex","Formes simples","Chouette","Robot","Quadrupède","Animal de profil"]{assert!(!there(&s,t),"{t}");}
}
/// Body and legs in one closed line: the three legs are cut out and doubled.
#[test]
fn an_insect_in_a_single_line(){
    let line=crate::solid::pieces::flow(&[[24.,160.],[60.,132.],[110.,136.],[150.,124.],[196.,126.],[232.,118.],[258.,136.],[248.,162.],[206.,166.],[200.,170.],[214.,190.],[232.,250.],[246.,264.],[222.,264.],[204.,196.],[188.,172.],
        [176.,172.],[176.,198.],[168.,252.],[180.,266.],[156.,266.],[162.,198.],[158.,172.],[146.,172.],[116.,194.],[92.,252.],[76.,266.],[66.,262.],[84.,246.],[106.,186.],[122.,170.],[90.,190.],[50.,190.],[24.,160.]]);
    let mut p=pad(vec![line],INSECT,true);
    let o=p.object().unwrap();
    let s=crate::solid::build(&o).unwrap();
    let legs:Vec<_>=s.parts.iter().filter(|p|p.axis.len()>1).map(|p|p.mask).collect();
    assert_eq!((s.parts.len(),legs.len()),(7,6));
    // No two of them on the same bones.
    for (i,a) in legs.iter().enumerate(){for b in &legs[i+1..]{assert!(!a.meets(*b),"{a:?} {b:?}");}}
}

/// Any joint can go from a skeleton with one click, ready-made ones included.
#[test]
fn a_click_removes_a_bone(){
    let _shelf=crate::library::SHELF.lock().unwrap_or_else(|e|e.into_inner());
    let mut app=super::motion_tests::app(vec![vec![]]);
    app.pad=Some(pad(vec![],INSECT,true));
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,1600.);s.play(&mut app,vec![]);
    let page=|s:&Screen,p:[f32;2]|{
        let r=Rect::from_min_max(Pos2::new(220.,s.texts.iter().find(|t|t.0=="Atelier d’objets").unwrap().1.max.y+10.),Pos2::new(s.size.x,s.size.y));
        r.center()+Vec2::new(p[0]-150.,p[1]-160.)*((r.height()-20.)/320.)
    };
    let bones=|a:&App|a.pad.as_ref().unwrap().anatomy.bones.len();
    let middle=|a:&App,b:usize|{let [p,q]=a.pad.as_ref().unwrap().anatomy.ends(b);[(p[0]+q[0])*0.5,(p[1]+q[1])*0.5]};
    // Without choosing « Déplacer les points » first.
    s.click(&mut app,"🗑 Supprimer un os");
    let at=page(&s,middle(&app,5));
    s.drag(&mut app,at,Vec2::ZERO);
    assert_eq!(bones(&app),11,"the whole front leg goes");
    // The main bone stays, and says why; beside the skeleton nothing goes.
    let at=page(&s,middle(&app,0));s.drag(&mut app,at,Vec2::ZERO);
    assert!(bones(&app)==11&&app.pad.as_ref().unwrap().message.contains("os principal"));
    let at=page(&s,[20.,20.]);s.drag(&mut app,at,Vec2::ZERO);
    assert_eq!(bones(&app),11);
    s.click(&mut app,"Annuler");
    assert_eq!(bones(&app),14);
    // A ready-made skeleton becomes one's own.
    s.click(&mut app,"Quadrupède");
    s.click(&mut app,"Ajouter / supprimer des os");
    let a=app.pad.as_ref().unwrap().anatomy.clone();
    assert!(a.kind==OWN&&a.bones.len()==13&&a.skull()==Some(3)&&a.limbs().len()==2,"{a:?}");
    s.click(&mut app,"🗑 Supprimer un os");
    let at=page(&s,middle(&app,3));s.drag(&mut app,at,Vec2::ZERO);
    assert_eq!(bones(&app),12);
}
/// Ready-made skeletons set free: same model at rest, every limb still moves.
#[test]
fn a_ready_made_skeleton_set_free_keeps_its_model(){
    let cam=obj3d::Camera::default();
    let q=crate::anatomy::quadruped();
    for (lines,kind,side) in [(crate::anatomy::lantern(),1,false),([0,1,2,4,6,7].map(|i|q[i].clone()).to_vec(),2,true),(super::parts::bird().0,3,true)]{
        let mut p=pad(lines,kind,side);
        // The example comes with its skeleton in place and its wing apart.
        if kind==3{p.start_sheet(sheets().iter().position(|s|s.0=="Oiseau").unwrap());}
        if kind==1{p.anatomy=crate::anatomy::lantern_bones();}
        assert_eq!(if side{p.once()}else{[true;2]},[true;2]);
        let before=crate::solid::build(&p.object().unwrap()).unwrap();
        p.loosen();
        let o=p.object().unwrap();
        let s=crate::solid::build(&o).unwrap();
        assert_eq!(s.parts.len(),before.parts.len(),"{kind}");
        let rest=s.pose(&o,&cam).unwrap();
        for (j,name) in o.joint_names(){
            let mut m=o.clone();m.set_joint(j,[0.,0.,0.6]);
            let now=crate::solid::build(&m).unwrap().pose(&m,&cam).unwrap();
            assert!(rest.iter().zip(&now).any(|(a,b)|obj3d::len(obj3d::sub(*a,*b))>1.),"{kind} {name}");
        }
    }
}
#[test]
#[ignore]
fn loose_picture(){
    let mut sheet=image::RgbaImage::new(1600,900);
    let q=crate::anatomy::quadruped();
    for (row,(lines,kind,side)) in [(crate::anatomy::lantern(),1,false),([0,1,2,4,6,7].map(|i|q[i].clone()).to_vec(),2,true),(super::parts::bird().0,3,true)].into_iter().enumerate(){
        for free in [false,true]{
            let mut p=pad(lines.clone(),kind,side);
            if kind==3{p.start_sheet(sheets().iter().position(|s|s.0=="Oiseau").unwrap());}
        if kind==1{p.anatomy=crate::anatomy::lantern_bones();}
            if free{p.loosen();}
            let base=p.object().unwrap();
            for bend in [false,true]{
                let mut o=base.clone();
                o.pos=[480.,270.];o.size=30.;o.width=2.;o.rot=[0.5,0.,0.];
                if bend{for (i,(j,n)) in o.joint_names().into_iter().enumerate(){if ["Cuisse","Bras","Hanche","Épaule","Tête","Aile"].iter().any(|w|n.starts_with(w)){o.set_joint(j,[0.,0.,if i%2==0{0.5}else{-0.5}]);}}}
                let im=crate::export::render_image(&crate::model::Drawing{strokes:vec![],objects:vec![o]},&obj3d::Camera::default(),960);
                image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&im,280,120,400,300).to_image(),((free as usize+2*bend as usize)*400) as i64,(row*300) as i64);
            }
        }
    }
    sheet.save("shots/os-libres.png").unwrap();
}
/// A small drawing low on the page opens where it was, and nothing is ever out of the page.
#[test]
fn a_model_opens_where_it_was_drawn(){
    let small:crate::sketch::Lines=ant().iter().map(|l|l.iter().map(|p|[60.+p[0]*0.3,180.+p[1]*0.3]).collect()).collect();
    let mut p=pad(small.clone(),0,true);
    p.anatomy=Anatomy::insect(true).framed([0.,0.,300.,300.],[60.,180.,150.,270.]);
    // A bone that goes far beyond the drawing.
    p.anatomy.grow(0,Err([100.,220.]),[100.,30.]).unwrap();
    let o=p.object().unwrap();
    let o:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
    let near=|a:&[[f32;2]],b:&[[f32;2]]|a.len()==b.len()&&a.iter().zip(b).all(|(p,q)|dist(*p,*q)<0.05);
    let mut again=SketchPad::blank();
    assert!(again.open(&o,None));
    assert!(near(&again.anatomy.points,&p.anatomy.points));
    assert!(again.views[0].iter().zip(&small).all(|(a,b)|near(a,b)));
    // From before, or placed out of sight: all of it fits in the page.
    for sheet in [None,Some([150.,160.,200.]),Some([900.,160.,10.]),Some([f32::NAN,0.,1.])]{
        let mut old=o.clone();old.sheet=sheet;
        let mut q=SketchPad::blank();
        assert!(q.open(&old,None));
        for p in q.views[0].iter().flatten().chain(&q.anatomy.points){assert!(p[0]>=14.&&p[0]<=286.&&p[1]>=14.&&p[1]<=306.,"{p:?}");}
        let back=q.object().unwrap();
        assert!(near(&back.anatomy.points.iter().map(|p|[p[0]*30.,p[1]*30.]).collect::<Vec<_>>(),&o.anatomy.points.iter().map(|p|[p[0]*30.,p[1]*30.]).collect::<Vec<_>>()));
    }
}
/// A kept skeleton stays in the page, and in the next drawing.
#[test]
fn a_kept_skeleton_stays_in_sight(){
    let _shelf=crate::library::SHELF.lock().unwrap_or_else(|e|e.into_inner());
    let file=crate::library::dir().with_file_name("Squelettes").join("Cadre.json");
    // Kept while only a small head was drawn: its frame is much smaller than the bones.
    let head=vec![(0..=24).map(|k|{let t=k as f32*std::f32::consts::TAU/24.;[230.+16.*t.cos(),110.+14.*t.sin()]}).collect::<Vec<_>>()];
    let mut p=pad(head,0,true);
    p.anatomy=Anatomy::insect(true);
    p.keep_named("Cadre");
    for lines in [vec![],ant()]{
        let empty=lines.is_empty();
        let mut app=super::motion_tests::app(vec![vec![]]);
        app.pad=Some(pad(lines,0,true));
        let mut s=Screen::new(&mut app);
        s.size=Vec2::new(1500.,1600.);s.play(&mut app,vec![]);
        s.click(&mut app,"Cadre");
        let a=app.pad.as_ref().unwrap().anatomy.clone();
        assert_eq!(a.kind,OWN);
        for q in &a.points{assert!(q[0]>=5.&&q[0]<=295.&&q[1]>=5.&&q[1]<=315.,"{q:?}");}
        if empty{assert_eq!(a.points,Anatomy::insect(true).points);}
    }
    std::fs::remove_file(file).unwrap();
}
/// The sample cat from every side, still, speaking and walking.
#[test]
#[ignore]
fn cat_picture(){
    let mut sheet=image::RgbaImage::new(2000,2000);
    for (row,(name,sound,walk)) in [("Chat",0,false),("Chat",3,false),("Chat",0,true),("Oiseau",3,false),("Automate",3,false)].into_iter().enumerate(){
        let mut p=SketchPad::blank();
        p.start_sheet(sheets().iter().position(|s|s.0==name).unwrap());
        let base=p.object().unwrap();
        for (k,(yaw,pitch)) in [(0.,0.),(0.76,0.),(1.5708,0.),(-0.6,0.),(0.5,-0.7)].into_iter().enumerate(){
            let mut o=base.clone();
            o.pos=[480.,270.];o.size=if name=="Oiseau"{24.}else{42.};o.width=2.;o.rot=[yaw,pitch,0.];
            if walk{for (j,a) in [(4,0.4),(7,-0.4),(10,-0.35),(13,0.35),(3,0.3),(64,0.3),(65,-0.5),(66,-0.6)]{o.set_joint(j,[0.,0.,a]);}}
            crate::mouth::say(&mut o,sound);
            let im=crate::export::render_image(&crate::model::Drawing{strokes:vec![],objects:vec![o]},&obj3d::Camera::default(),960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&im,280,70,400,400).to_image(),(k*400) as i64,(row*400) as i64);
        }
    }
    sheet.save("shots/chat.png").unwrap();
    // The mouths, closer.
    let mut sheet=image::RgbaImage::new(1920,1560);
    for (row,(name,at)) in [("Chat",[285.,93.]),("Oiseau",[245.,125.]),("Automate",[150.,55.])].into_iter().enumerate(){
        let mut p=SketchPad::blank();
        p.start_sheet(sheets().iter().position(|s|s.0==name).unwrap());
        let [l,t,r,b]=crate::sketch::bounds(&p.views[0]);
        let k=7.65/(b-t)*170.;
        let base=p.object().unwrap();
        for (n,(sound,yaw)) in [(0,1.5708),(3,0.),(3,0.7),(6,1.3)].into_iter().enumerate(){
            let mut o=base.clone();
            o.size=170.;o.width=2.5;o.rot=[yaw,0.,0.];
            o.pos=[480.-(at[0]-(l+r)*0.5)*k*yaw.cos(),270.-(at[1]-(t+b)*0.5)*k];
            crate::mouth::say(&mut o,sound);
            let im=crate::export::render_image(&crate::model::Drawing{strokes:vec![],objects:vec![o]},&obj3d::Camera::default(),960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&im,240,10,480,520).to_image(),(n*480) as i64,(row*520) as i64);
        }
    }
    sheet.save("shots/bouches-exemples.png").unwrap();
}
/// The sample cat: two ears, four legs, a jaw that opens, and one mouth in one piece from the front.
#[test]
fn the_sample_cat_is_whole(){
    let cam=obj3d::Camera::default();
    let mut p=SketchPad::blank();
    p.start_sheet(sheets().iter().position(|s|s.0=="Chat").unwrap());
    assert_eq!(p.once(),[true;2],"each leg is drawn once");
    let base=p.object().unwrap();
    let s=crate::solid::build(&base).unwrap();
    // Body and head, tail; two ears and four legs.
    assert_eq!(s.parts.len(),8);
    // The legs of one flank are those of the other, as in a mirror, joints included.
    for line in [3,4]{
        let legs:Vec<_>=s.parts.iter().filter(|q|q.piece==crate::paint::LINE+line).collect();
        assert!(legs.len()==2&&legs[0].verts.iter().zip(&legs[1].verts).all(|(a,b)|a[0]==b[0]&&a[1]==b[1]&&a[2]==-b[2]));
    }
    for (near,far) in [(4,7),(5,8),(6,9),(10,13),(11,14),(12,15)]{
        let (a,b)=(s.pivots[near],s.pivots[far]);
        assert!(a[0]==b[0]&&a[1]==b[1]&&(a[2]+b[2]).abs()<1e-4&&a[2]< -0.05,"{a:?} {b:?}");
    }
    let ears:Vec<_>=s.parts.iter().filter(|q|q.piece==crate::paint::LINE+1).collect();
    let wide=|q:&crate::solid::Part|{let z=q.verts.iter().map(|v|v[2]).fold([f32::MAX,f32::MIN],|a,z|[a[0].min(z),a[1].max(z)]);(z[0],z[1])};
    let (a,b)=(wide(ears[0]),wide(ears[1]));
    assert!(ears.len()==2&&(a.1<0.&&b.0>0.||b.1<0.&&a.0>0.),"{a:?} {b:?}");
    // Shut, its line goes across the lips without a hole.
    let lips=s.details.iter().flatten().filter(|d|d.0[0]>base.mouth.as_ref().unwrap().line[0][0]-0.12&&(d.0[1]-base.mouth.as_ref().unwrap().line[0][1]).abs()<0.12).map(|d|d.0[2]).collect::<Vec<_>>();
    let mut z=lips.clone();z.sort_by(f32::total_cmp);
    let gap=z.windows(2).map(|w|w[1]-w[0]).fold(0.,f32::max);
    assert!(z.len()>4&&gap<0.12,"{gap} {z:?}");
    let mut o=base.clone();crate::mouth::say(&mut o,3);
    let open=crate::solid::build(&o).unwrap();
    for piece in [crate::mouth::INSIDE,crate::mouth::TEETH,crate::mouth::TONGUE]{assert!(open.parts.iter().any(|p|p.piece==piece),"{piece}");}
    assert!(open.pose(&o,&cam).unwrap().iter().flatten().all(|v|v.is_finite()));
}
/// Every example has its mouth: a jaw for the cat and the bird, a drawn one for the robot.
#[test]
fn the_examples_speak(){
    for (name,jaw) in [("Chat",true),("Oiseau",true),("Automate",false)]{
        let mut p=SketchPad::blank();
        p.start_sheet(sheets().iter().position(|s|s.0==name).unwrap());
        let o=p.object().unwrap();
        assert!(crate::mouth::speaks(&o)&&crate::mouth::articulated(&o)==jaw,"{name}");
        let look=|sound:u8|{let mut o=o.clone();crate::mouth::say(&mut o,sound);serde_json::to_string(&(obj3d::strokes(std::slice::from_ref(&o),&obj3d::Camera::default()).to_vec(),crate::mouth::render(&o,&obj3d::Camera::default()))).unwrap()};
        assert!(look(0)!=look(3)&&look(3)!=look(7),"{name}");
    }
}
/// The three bones of the tail move the tail, and nothing else does.
#[test]
fn a_tail_has_its_bones(){
    use crate::anatomy::TAILS;
    let cam=obj3d::Camera::default();
    // The body, its legs and its tail in a single gesture.
    let mut line=crate::profile_tests::traced();
    line[0].pop();
    line[0].extend([[44.,148.],[24.,133.],[9.,98.],[5.,64.],[19.,62.],[22.,90.],[36.,119.],[58.,129.]]);
    line[0].remove(0);let start=line[0][0];line[0].push(start);
    let mut whole=pad(line,2,true);
    let cat={let mut p=SketchPad::blank();p.start_sheet(sheets().iter().position(|s|s.0=="Chat").unwrap());p.object().unwrap()};
    let pose=|o:&Object3D|crate::solid::build(o).unwrap().pose(o,&cam).unwrap();
    let s=crate::solid::build(&cat).unwrap();
    let owner:Vec<usize>=s.parts.iter().enumerate().flat_map(|(k,p)|std::iter::repeat_n(k,p.verts.len())).collect();
    let tail=s.parts.iter().position(|p|p.piece==crate::paint::LINE+2).unwrap();
    let rest=pose(&cat);
    let moved=|j:usize|{
        let mut o=cat.clone();o.rotate_joint_on_screen(j,0.5,&cam);
        assert!(o.joint(j)[2].abs()>0.3,"{j}");
        let mut v:Vec<usize>=owner.iter().zip(rest.iter().zip(&pose(&o))).filter(|(_,(a,b))|obj3d::len(obj3d::sub(**a,**b))>0.5).map(|v|*v.0).collect();
        v.dedup();v
    };
    let names=cat.joint_names();
    for j in TAILS{
        assert_eq!(moved(j),vec![tail],"{j}");
        assert!(names.iter().any(|n|n.0==j)&&cat.joint_handles(&cam).iter().any(|h|h.0==j));
    }
    // The rest of the skeleton is still there, at the same place as without a tail.
    let plain={let mut o=cat.clone();o.anatomy.points.truncate(21);o};
    let (all,before)=(cat.joint_handles(&cam),plain.joint_handles(&cam));
    assert_eq!((all.len(),before.len()),(18,15));
    for h in &before{assert!(all.contains(h)&&cat.bone_axis(h.0,&cam)==plain.bone_axis(h.0,&cam),"{h:?}");}
    assert_eq!(cat.skeleton_lines(&cam).len(),18);
    for j in 1..16{let m=moved(j);assert!(!m.is_empty()&&!m.contains(&tail),"{j}");}
    // Kept in a file, and shown in the workshop where they were.
    let mut again=SketchPad::blank();
    assert!(again.open(&serde_json::from_str(&serde_json::to_string(&cat).unwrap()).unwrap(),None));
    assert!(again.anatomy.tail().is_some());
    // From before: no bones in the tail until the model is opened; then they follow the drawing.
    let mut old=cat.clone();old.anatomy.points.truncate(21);
    assert!(old.anatomy.active()&&old.joint_names().iter().all(|n|n.0<64));
    pose(&old);
    let mut again=SketchPad::blank();assert!(again.open(&old,None));
    let (t,line)=(again.anatomy.tail().unwrap(),&again.views[0][2]);
    for q in t{assert!(line.iter().any(|p|dist(*p,q)<14.),"{q:?}");}
    assert!(dist(t[3],[13.,66.])<14.,"{t:?}");
    // No tail drawn: no joint for it.
    let o={let q=crate::anatomy::quadruped();pad([0,2,3,4,5,6,7].map(|i|q[i].clone()).to_vec(),2,true).object().unwrap()};
    assert!(o.joint_handles(&cam).iter().all(|h|h.0<64));
    // In one line with the body, it bends too.
    let drawn=whole.object().unwrap();
    let place=crate::solid::build(&drawn).unwrap();
    assert!(place.extra.iter().any(|e|e.0==TAILS[0]),"the tail of a single line");
    {
        let mut o=drawn.clone();o.set_joint(TAILS[0],[0.,0.,0.6]);
        assert!(pose(&o).iter().flatten().all(|v|v.is_finite())&&pose(&o)!=pose(&drawn));
    }
}
