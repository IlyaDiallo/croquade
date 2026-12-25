// Checks of the wings drawn apart: volume, joints, folding, undo, files and the panel.
use super::*;
use super::motion_tests::Screen;
use crate::solid::{build,pieces::{self,Piece,PART,WINGS}};

fn bird()->SketchPad{
    let mut pad=SketchPad::blank();
    pad.start_sheet(sheets().iter().position(|s|s.0=="Oiseau").unwrap());
    pad
}
fn flap(o:&mut Object3D,v:f32){let p=pieces::list(o)[0].clone();pieces::write(o,&p,pieces::controls(&p)[0],v);}
fn wings(o:&Object3D)->Vec<(usize,Vec<[f32;3]>)>{
    let s=build(o).unwrap();
    let cam=FLAT;
    let all=s.pose(o,&cam).unwrap();
    let mut at=0;
    s.parts.iter().filter_map(|p|{
        let v=all[at..at+p.verts.len()].to_vec();at+=p.verts.len();
        (pieces::owner(p.piece)==Some((0,0))).then_some(((p.verts[0][2]>0.) as usize,v))
    }).collect()
}

#[test]
fn a_wing_drawn_from_above_is_thin_and_on_both_sides(){
    let mut pad=bird();
    let o=pad.object().unwrap();
    let s=build(&o).unwrap();
    let own:Vec<_>=s.parts.iter().filter(|p|pieces::owner(p.piece)==Some((0,0))).collect();
    assert_eq!(own.len(),2,"one wing on each flank");
    let size=|v:&[[f32;3]],k:usize|v.iter().map(|p|p[k]).fold(f32::MIN,f32::max)-v.iter().map(|p|p[k]).fold(f32::MAX,f32::min);
    for w in &own{
        let (chord,thick,span)=(size(&w.verts,0),size(&w.verts,1),size(&w.verts,2));
        assert!(span>chord&&chord>8.*thick&&thick>0.05,"{span} {chord} {thick}");
    }
    for (a,b) in own[0].verts.iter().zip(&own[1].verts){assert!((a[0]-b[0]).abs()+(a[1]-b[1]).abs()+(a[2]+b[2]).abs()<1e-5);}
    // Each one faces outwards.
    for w in &own{
        let c=w.verts.iter().fold([0.;3],|c,v|obj3d::add(c,obj3d::mul(*v,1./w.verts.len() as f32)));
        let volume:f32=w.tris.iter().map(|t|{let [a,b,c]=t.map(|i|obj3d::sub(w.verts[i as usize],c));obj3d::dot(a,obj3d::cross(b,c))}).sum();
        let body=&s.parts[0];
        let same:f32=body.tris.iter().map(|t|{let [a,b,c]=t.map(|i|body.verts[i as usize]);obj3d::dot(a,obj3d::cross(b,c))}).sum();
        assert!(volume*same>0.,"{volume} {same}");
    }
    // The wing starts inside the body and the wing at rest is not there.
    assert!(own[0].verts.iter().map(|v|v[2].abs()).fold(f32::MAX,f32::min)<s.seats[0]);
    assert!(s.fold&&s.parts.iter().all(|p|p.piece!=crate::paint::LINE+4));
    let mut rest=o.clone();pieces::fold(&mut rest,true);
    let r=build(&rest).unwrap();
    assert!(r.parts.iter().filter(|p|p.piece>=PART).count()==1&&r.parts.iter().filter(|p|p.piece==crate::paint::LINE+4).count()==2);
    // A model without a wing apart shows the one of its profile, as before.
    pad.side.as_mut().unwrap().pieces.clear();
    let plain=build(&pad.object().unwrap()).unwrap();
    assert_eq!(plain.parts.len()+1,r.parts.len(),"the fan tail stays");
}

#[test]
fn wings_beat_without_the_body(){
    let o=bird().object().unwrap();
    let still=wings(&o);
    let tip=|w:&[(usize,Vec<[f32;3]>)],k:usize|w[k].1.iter().copied().max_by(|a,b|a[2].abs().total_cmp(&b[2].abs())).unwrap();
    let mut up=o.clone();flap(&mut up,0.8);
    let high=wings(&up);
    // On the sheet, y goes down.
    for k in 0..2{assert!(tip(&high,k)[1]<tip(&still,k)[1]-1.*o.size,"wing {k}: {:?} {:?}",tip(&high,k),tip(&still,k));}
    let top=|k:usize|high[k].1.iter().map(|p|p[1]).fold(f32::MAX,f32::min);
    assert!((top(0)-top(1)).abs()<0.5*o.size,"{} {}",top(0),top(1));
    let cam=obj3d::Camera::default();
    let (s,a,b)=(build(&o).unwrap(),build(&o).unwrap().pose(&o,&cam).unwrap(),build(&up).unwrap().pose(&up,&cam).unwrap());
    let mut at=0;
    for p in &s.parts{
        let n=at..at+p.verts.len();at=n.end;
        if p.piece<PART{assert!(a[n.clone()].iter().zip(&b[n]).all(|(a,b)|obj3d::len(obj3d::sub(*a,*b))<1e-3));}
    }
    // The feathers bend beyond the elbow only.
    let mut bent=o.clone();bent.set_joint(5,[0.,0.9,0.]);
    let part=s.parts.iter().find(|p|p.piece>=PART&&p.verts[0][2]<0.).unwrap();
    let elbow=s.pivots[5][2];
    let moved=wings(&bent).into_iter().find(|w|w.0==0).unwrap().1;
    let base=still.iter().find(|w|w.0==0).unwrap();
    let mut most=[0f32;2];
    for ((v,a),b) in part.verts.iter().zip(&base.1).zip(&moved){
        let d=obj3d::len(obj3d::sub(*a,*b))/o.size;
        if v[2]>elbow*0.45{most[0]=most[0].max(d);}else if v[2]<elbow*1.4{most[1]=most[1].max(d);}
    }
    assert!(most[0]<0.1*most[1]&&most[1]>1.,"{most:?}");
    // The handles lie along the wing.
    let solid=build(&o).unwrap();
    for b in WINGS{let (p,q)=solid.bone(&o,&cam,b).unwrap();assert!((p[2]-q[2]).abs()>0.3*o.size,"bone {b}");}
}

#[test]
fn wing_files_undo_and_images(){
    let mut pad=bird();
    let mut o=pad.object().unwrap();
    // The model opens again just as it was.
    let copy:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
    assert_eq!(copy,o);
    let mut again=SketchPad::blank();
    assert!(again.open(&o,None));
    let back=again.object().unwrap();
    let (a,b)=(&o.side.as_ref().unwrap().pieces[0],&back.side.as_ref().unwrap().pieces[0]);
    assert!((a.size-b.size).abs()<1e-3&&(a.hook[0]-b.hook[0]).abs()+(a.hook[1]-b.hook[1]).abs()<1e-2&&a.lines==b.lines,"{a:?} {b:?}");
    // Projects write the wing once, whatever the number of images.
    o.uid=5;
    let mut p=Project::empty();
    p.panels[0].sketch.objects=vec![o.clone()];
    p.panels.push(p.panels[0].clone());
    pieces::fold(&mut p.panels[1].sketch.objects[0],true);
    let mut f=crate::motion::fold(&p);
    assert!(f.looks.len()==1&&f.panels[0].sketch.objects[0].side.as_ref().unwrap().pieces.is_empty());
    crate::motion::unfold(&mut f).unwrap();
    assert!(f.panels[0].sketch==p.panels[0].sketch&&f.panels[1].sketch==p.panels[1].sketch);
    // A new look keeps the wings of each image as they are held.
    let mut look=o.clone();look.color=[200,20,20,255];
    crate::motion::wear_everywhere(&mut p,&look);
    assert!(!p.panels[0].sketch.objects[0].folded&&p.panels[1].sketch.objects[0].folded);
    // What is seen changes with the wing.
    let key=|o:&Object3D|{let mut h=crate::motion::Mix(0);crate::motion::digest(o,&mut h);(h.0,crate::solid::key(o))};
    let mut other=o.clone();other.side.as_mut().unwrap().pieces[0].joints[1][0]+=1.;
    assert!(key(&o).0!=key(&other).0&&key(&o).1!=key(&other).1);
    let mut rest=o.clone();pieces::fold(&mut rest,true);
    assert!(key(&o).0!=key(&rest).0&&key(&o).1!=key(&rest).1);
    // Removing the drawing, then going back.
    pad.checkpoint();pad.side.as_mut().unwrap().pieces.clear();
    pad.undo_step(false);
    assert!(pad.piece().is_some());
    pad.set_side(false);
    assert!(pad.piece().is_none()&&pad.message.contains("parties"));
    pad.undo_step(false);
    assert!(pad.piece().is_some());
}

/// Colours laid on the wing go with it when it is moved or made larger.
#[test]
fn wing_colours_follow(){
    use crate::paint::{Dab,PaintStroke};
    let mut pad=bird();
    let o=pad.object().unwrap();
    let s=build(&o).unwrap();
    let part=s.parts.iter().find(|p|p.piece>=PART&&p.verts[0][2]>0.).unwrap();
    let far=part.verts.iter().copied().max_by(|a,b|a[2].total_cmp(&b[2])).unwrap();
    pad.paint.strokes.push(PaintStroke{brush:0,color:[200,0,0,255],size:0.3,free:false,from:0.,total:0.,pts:vec![Dab::new(far,part.piece);2]});
    let off=|pad:&mut SketchPad|{
        let o=pad.object().unwrap();
        let s=build(&o).unwrap();
        let d=pad.paint.strokes[0].pts[0];
        s.parts.iter().filter(|p|p.piece==d.piece).flat_map(|p|&p.verts).map(|v|obj3d::len(obj3d::sub(*v,d.p))).fold(f32::MAX,f32::min)
    };
    assert!(off(&mut pad)<0.01);
    let start=pad.piece().unwrap().clone();
    let mut s=Screen::new(&mut App::with(Project::empty(),String::new(),None,false));
    let mut app=App::with(Project::empty(),String::new(),None,false);
    pad.show_part(0);app.pad=Some(pad);
    s.size=Vec2::new(1500.,1000.);
    for _ in 0..3{s.play(&mut app,vec![]);}
    let (o0,k)=page(&s);
    let place=|p:[f32;2]|o0+Vec2::new(p[0],p[1])*k;
    // Takes the edge of the wing, slides it, then widens it by its frame.
    s.drag(&mut app,place([140.,96.]),Vec2::ZERO);
    assert_eq!(app.pad.as_ref().unwrap().picked,Some(0));
    s.drag(&mut app,place([140.,96.]),Vec2::new(0.,20.)*k);
    let pad=app.pad.as_mut().unwrap();
    assert!((pad.piece().unwrap().lines[0][20][1]-116.).abs()<1.5,"{:?}",pad.piece().unwrap().lines[0][20]);
    // The feathers follow.
    assert!((pad.piece().unwrap().lines[2][0][1]-start.lines[2][0][1]-20.).abs()<1.5);
    assert!(off(pad)<0.1,"moved: {}",off(pad));
    let b=crate::solid::bbox(&pad.piece().unwrap().lines[0]);
    s.drag(&mut app,place([b[0],(b[1]+b[3])*0.5]),Vec2::new(8.,0.)*k);
    let pad=app.pad.as_mut().unwrap();
    assert!((crate::solid::bbox(&pad.piece().unwrap().lines[0])[0]-b[0]-8.).abs()<1.5);
    assert!(off(pad)<0.12,"resized: {}",off(pad));
    // The elbow, then the place on the body.
    pad.tool=2;
    s.play(&mut app,vec![]);
    let e=app.pad.as_ref().unwrap().piece().unwrap().joints[1];
    s.drag(&mut app,place(e),Vec2::new(-15.,10.)*k);
    let now=app.pad.as_ref().unwrap().piece().unwrap().joints[1];
    assert!((now[0]-e[0]+15.).abs()<1.5&&(now[1]-e[1]-10.).abs()<1.5);
    s.click(&mut app,"Accrocher au corps…");
    assert_eq!((app.pad.as_ref().unwrap().tab,app.pad.as_ref().unwrap().tool),(0,HOOK));
    let h=app.pad.as_ref().unwrap().piece().unwrap().hook;
    s.drag(&mut app,place(h),Vec2::new(-20.,6.)*k);
    let pad=app.pad.as_mut().unwrap();
    let g=pad.piece().unwrap().hook;
    assert!((g[0]-h[0]+20.).abs()<1.5&&(g[1]-h[1]-6.).abs()<1.5,"{h:?} {g:?}");
    assert!(off(pad)<0.15,"hung elsewhere: {}",off(pad));
    // One step back for each gesture.
    pad.undo_step(false);
    assert_eq!(pad.piece().unwrap().hook,h);
}
/// The page of the workshop on the screen: place of a point, and scale.
fn page(s:&Screen)->(Pos2,f32){
    let r=s.shapes.iter().filter_map(|(_,x)|if let egui::Shape::Rect(r)=x{(r.fill==Color32::WHITE).then_some(r.rect)}else{None})
        .max_by(|a,b|a.area().total_cmp(&b.area())).unwrap();
    let k=(r.height()-20.)/320.;
    (r.center()-Vec2::new(150.,160.)*k,k)
}

/// From an empty profile to a bird that beats its wings, with the pointer only.
#[test]
fn a_wing_is_added_from_the_panel(){
    let mut app=App::with(Project::empty(),String::new(),None,false);
    let mut s=Screen::new(&mut app);
    let mut pad=SketchPad::blank();
    pad.start([parts::bird().0,vec![]],0,true);
    app.pad=Some(pad);
    s.size=Vec2::new(1500.,1300.);
    for _ in 0..3{s.play(&mut app,vec![]);}
    s.click(&mut app,"✚ Ajouter une partie");
    s.click(&mut app,"Ailes, vues de dessus");
    let pad=app.pad.as_ref().unwrap();
    assert!(pad.tab==APART&&pad.anatomy.kind==3&&pad.piece().unwrap().lines.is_empty());
    // A contour drawn by hand.
    let (o,k)=page(&s);
    let ring=&Piece::sample(pieces::WING).unwrap()[0];
    let press=|pos:Pos2,pressed:bool|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
    let at=|p:&[f32;2]|o+Vec2::new(p[0],p[1])*k;
    s.play(&mut app,vec![egui::Event::PointerMoved(at(&ring[0]))]);
    s.play(&mut app,vec![press(at(&ring[0]),true)]);
    for p in &ring[1..]{s.play(&mut app,vec![egui::Event::PointerMoved(at(p))]);}
    s.play(&mut app,vec![press(at(&ring[0]),false)]);
    s.play(&mut app,vec![]);
    assert_eq!(app.pad.as_ref().unwrap().piece().unwrap().lines.len(),1);
    s.click(&mut app,"Calculer la 3D");
    let pad=app.pad.as_ref().unwrap();
    let o=pad.preview.clone().expect("a volume");
    assert!(pad.tab==2&&build(&o).unwrap().parts.iter().filter(|p|p.piece>=PART).count()==2,"{}",pad.message);
    s.click(&mut app,"Repliées");
    assert!(app.pad.as_ref().unwrap().preview.as_ref().unwrap().folded);
    s.click(&mut app,"Ouvertes");
    // In a case, the same choice is next to the model.
    s.click(&mut app,"Ajouter au dessin");
    assert!(app.pad.is_none());
    s.size=Vec2::new(1500.,3600.);
    for _ in 0..3{s.play(&mut app,vec![]);}
    assert!(!app.target().unwrap().objects[0].folded);
    s.click(&mut app,"Repliées");
    assert!(app.target().unwrap().objects[0].folded);
    // Taking the wing away leaves the bird of the profile.
    let mut pad=bird();pad.show_part(0);app.pad=Some(pad);
    s.size=Vec2::new(1500.,1300.);
    for _ in 0..3{s.play(&mut app,vec![]);}
    s.click(&mut app,"Retirer cette partie");
    assert!(app.pad.as_ref().unwrap().pieces().len()==1&&app.pad.as_ref().unwrap().tab==0);
}

#[test]
fn wing_pictures(){
    let o=bird().object().unwrap();
    let cam=obj3d::Camera::default();
    let half=std::f32::consts::FRAC_PI_2;
    let views=[([0.,0.,0.],0.),([0.5,-0.3,0.],0.),([half,0.,0.],0.),([0.,-1.5,0.],0.),([0.6,-0.25,0.],0.7),([half,0.1,0.],0.9),([0.5,-0.2,0.],-0.7),([0.5,-0.3,0.],9.)];
    let mut sheet=image::RgbaImage::new(1920,1080);
    for (i,(rot,a)) in views.into_iter().enumerate(){
        let mut o=o.clone();
        o.rot=rot;o.pos=[480.,270.];o.size=19.;o.width=2.4;
        if a==9.{pieces::fold(&mut o,true);o.size=26.;}else{flap(&mut o,a);}
        let d=Drawing{strokes:vec![],objects:vec![o]};
        let tile=export::render_image(&d,&cam,960);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,240,0,480,540).to_image(),(i%4) as i64*480,(i/4) as i64*540);
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/wings.png").unwrap();
}

/// A dog with every kind of part.
fn chimera()->SketchPad{
    let mut pad=SketchPad::blank();
    pad.start([crate::profile_tests::dog()[0].clone(),vec![]],2,true);
    for (kind,view) in [(pieces::WING,pieces::ABOVE),(pieces::TAIL,pieces::ABOVE),(pieces::FIN,pieces::ABOVE),(pieces::EAR,pieces::FRONT)]{
        pad.add_part(kind,view);
        let k=pad.part;
        pad.side.as_mut().unwrap().pieces[k].lines=Piece::sample(kind).unwrap();
    }
    pad
}
/// Where each part is on the flat view: its points at rest and now.
fn place(o:&Object3D,id:usize)->Vec<([f32;3],[f32;3])>{
    let s=build(o).unwrap();
    let all=s.pose(o,&FLAT).unwrap();
    let mut at=0;
    s.parts.iter().flat_map(|p|{
        let v=all[at..at+p.verts.len()].to_vec();at+=p.verts.len();
        if pieces::owner(p.piece).map(|o|o.0)==Some(id){p.verts.iter().copied().zip(v).collect()}else{vec![]}
    }).collect()
}

#[test]
fn any_part_is_hung_and_moves_alone(){
    let mut pad=chimera();
    assert_eq!(pad.anatomy.kind,2,"the skeleton is kept");
    let o=pad.object().unwrap();
    let s=build(&o).unwrap();
    let count=|id:usize|s.parts.iter().filter(|p|pieces::owner(p.piece).map(|o|o.0)==Some(id)).count();
    assert_eq!([0,1,2,3].map(count),[2,1,2,2],"wings, a tail in one piece, fins, ears");
    // Everything is the same on both sides.
    for id in 0..4{
        let z:Vec<f32>=place(&o,id).iter().map(|v|v.0[2]).collect();
        let (a,b)=(z.iter().copied().fold(0.,f32::min),z.iter().copied().fold(0.,f32::max));
        assert!((a+b).abs()<0.05*b&&b>0.2,"{id}: {a} {b}");
    }
    // Ears stand up, the others lie flat.
    let size=|id:usize,k:usize|{let v=place(&o,id);v.iter().map(|p|p.0[k]).fold(f32::MIN,f32::max)-v.iter().map(|p|p.0[k]).fold(f32::MAX,f32::min)};
    assert!(size(3,1)>4.*size(3,0)&&size(1,0)>4.*size(1,1)&&size(2,2)>4.*size(2,1));
    for p in pieces::list(&o).to_vec(){for (n,c) in pieces::controls(&p).into_iter().enumerate(){
        let mut moved=o.clone();
        pieces::write(&mut moved,&p,c,0.6);
        assert!((pieces::read(&moved,&p,c)-0.6).abs()<1e-5);
        for id in 0..4{
            let most=place(&o,id).iter().zip(place(&moved,id)).map(|(a,b)|obj3d::len(obj3d::sub(a.1,b.1))).fold(0.,f32::max);
            assert!((most>0.2*o.size)==(id==p.id),"{} {}: part {id} moves by {most}",p.name,c.name);
        }
        // Each word says where it goes: up, forward, outwards.
        let tip=|o:&Object3D,far:bool|{
            let b=pieces::FIRST+6*p.id+if far{3}else{0};
            build(o).unwrap().bone(o,&FLAT,b).unwrap().1
        };
        let (a,b)=(tip(&o,false),tip(&moved,false));
        let gone=match c.name{"Battement"|"Lever"=>a[1]-b[1],"Avancer"=>b[0]-a[0],"Écarter"=>a[2]-b[2],_=>1.};
        assert!(gone>0.1,"{} {}: {a:?} {b:?}",p.name,c.name);
        if !p.middle{let (f,g)=(tip(&o,true),tip(&moved,true));assert!(((f[1]-g[1])-(a[1]-b[1])).abs()<0.2*o.size&&((g[0]-f[0])-(b[0]-a[0])).abs()<0.2*o.size,"{n}");}
    }}
    // The round handles on the drawing do it too, one side at a time.
    let bone=pieces::FIRST+6*3;
    assert!(o.joint_handles(&FLAT).iter().any(|h|h.0==bone));
    let mut hand=o.clone();hand.rot[0]=std::f32::consts::FRAC_PI_2;
    let before=place(&hand,3);
    hand.rotate_joint_on_screen(bone,0.5,&FLAT);
    let after=place(&hand,3);
    let most=|near:bool|before.iter().zip(&after).filter(|v|(v.0.0[2]<0.)==near).map(|(a,b)|obj3d::len(obj3d::sub(a.1,b.1))).fold(0.,f32::max);
    assert!(most(true)>0.2*o.size&&most(false)<0.01*o.size);
    // The ears follow the head, the tail does not.
    let mut nod=o.clone();nod.set_joint(3,[0.,0.,0.6]);
    let far=|id:usize|place(&o,id).iter().zip(place(&nod,id)).map(|(a,b)|obj3d::len(obj3d::sub(a.1,b.1))).fold(0.,f32::max);
    assert!(far(3)>0.1*o.size&&far(1)<0.01*o.size);
}

/// A tail drawn from the middle line and back, closed or not, or on both sides of it.
#[test]
fn half_a_shape_is_enough_in_the_middle(){
    let half=vec![[150.,60.],[180.,120.],[215.,200.],[190.,235.],[150.,245.]];
    let mut closed=half.clone();closed.push([150.,150.]);closed.push([150.,60.]);
    let mut full=half.clone();full.extend(half.iter().rev().map(|p|[300.-p[0],p[1]]));
    let hasty:Vec<[f32;2]>=half.iter().map(|p|[p[0]+4.,p[1]]).collect();
    let mut wide=vec![];
    for l in [half,closed,full,hasty]{
        let mut pad=SketchPad::blank();
        pad.start([crate::profile_tests::dog()[0].clone(),vec![]],2,true);
        pad.add_part(pieces::TAIL,pieces::ABOVE);
        pad.side.as_mut().unwrap().pieces[0].lines=vec![l];
        let o=pad.object().unwrap();
        let s=build(&o).unwrap();
        let own:Vec<_>=s.parts.iter().filter(|p|p.piece>=PART).collect();
        assert_eq!(own.len(),1);
        let z=|f:fn(f32,f32)->f32,i:f32|own[0].verts.iter().map(|v|v[2]).fold(i,f);
        let (a,b)=(z(f32::min,9.),z(f32::max,-9.));
        assert!((a+b).abs()<0.03*b,"{a} {b}");
        // No slit along the middle.
        assert!(own[0].verts.iter().any(|v|v[2].abs()<0.05*b));
        wide.push(b);
    }
    assert!(wide.iter().all(|w|(w/wide[0]-1.).abs()<0.12),"{wide:?}");
}

#[test]
fn parts_keep_their_colours_and_poses(){
    use crate::paint::{Dab,PaintStroke};
    let mut pad=chimera();
    let mut o=pad.object().unwrap();
    for p in pieces::list(&o).to_vec(){pieces::write(&mut o,&p,pieces::controls(&p)[0],0.4);}
    for id in 0..4{
        let v=build(&o).unwrap().parts.iter().find(|p|pieces::owner(p.piece).map(|o|o.0)==Some(id)).map(|p|(p.verts[0],p.piece)).unwrap();
        pad.paint.strokes.push(PaintStroke{brush:0,color:[200,0,0,255],size:0.3,free:false,from:0.,total:0.,pts:vec![Dab::new(v.0,v.1);2]});
    }
    // The fan tail goes; the others keep what they had.
    pad.show_part(1);
    let mut app=App::with(Project::empty(),String::new(),None,false);
    app.pad=Some(pad);
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,1300.);
    for _ in 0..3{s.play(&mut app,vec![]);}
    assert!(s.texts.iter().any(|t|t.0=="4   Queue")&&s.texts.iter().any(|t|t.0=="6   Oreille"));
    s.click(&mut app,"Retirer cette partie");
    let pad=app.pad.as_mut().unwrap();
    assert_eq!(pad.pieces().iter().map(|p|p.id).collect::<Vec<_>>(),[0,2,3]);
    assert_eq!(pad.paint.strokes.iter().map(|s|pieces::owner(s.pts[0].piece).unwrap().0).collect::<Vec<_>>(),[0,2,3]);
    let new=pad.object().unwrap();
    let mut worn=o.clone();
    crate::motion::wear(&mut worn,&new);
    for p in pieces::list(&new){assert!((pieces::read(&worn,p,pieces::controls(p)[0])-0.4).abs()<1e-5,"{}",p.name);}
    assert_eq!(worn.joint(pieces::FIRST+6),[0.;3],"a new part starts at rest");
    // A part moved in one image moves in the next ones, even if they never had a pose.
    let mut later=new.clone();
    let (a,b)=(crate::motion::Pose::of(&new),crate::motion::Pose::of(&worn));
    crate::motion::carry(&a,&b,&mut later);
    let ear=pieces::list(&new)[2].clone();
    assert!((pieces::read(&later,&ear,pieces::controls(&ear)[0])-0.4).abs()<1e-3);
    // Half way between two poses.
    let mid=crate::motion::between(&new,&worn,0.5,0.);
    assert!((pieces::read(&mid,&ear,pieces::controls(&ear)[0])-0.2).abs()<1e-3);
    // A removed place is used again without the old picture or name clash.
    pad.add_part(pieces::EAR,pieces::FRONT);
    assert!(pad.piece().unwrap().id==1&&pad.piece().unwrap().name=="Oreille 2");
    // Wings from the version before open as they were.
    let old=r#"{"lines":[[[1.0,2.0]]],"joints":[[0.0,0.0],[1.0,0.0],[2.0,0.0],[3.0,0.0]],"hook":[1.0,1.0],"size":0.5}"#;
    let p:Piece=serde_json::from_str(old).unwrap();
    assert!((p.kind,p.view,p.middle,p.title())==(pieces::WING,pieces::ABOVE,false,"Aile")&&p.thick==0.07);
}

/// The panel of a part: once or twice, leaning, and its sliders on the volume and in a case.
#[test]
fn parts_are_set_from_the_panels(){
    let mut app=App::with(Project::empty(),String::new(),None,false);
    let mut pad=chimera();
    pad.show_part(2);
    app.pad=Some(pad);
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,1300.);
    for _ in 0..3{s.play(&mut app,vec![]);}
    s.click(&mut app,"Au milieu");
    assert!(app.pad.as_ref().unwrap().piece().unwrap().middle);
    s.click(&mut app,"Annuler");
    assert!(!app.pad.as_ref().unwrap().piece().unwrap().middle);
    // The slider is just left of its name.
    let lean=s.texts.iter().find(|t|t.0=="Inclinaison").unwrap().1.left_center()-Vec2::new(60.,0.);
    s.drag(&mut app,lean,Vec2::new(25.,0.));
    let pad=app.pad.as_ref().unwrap();
    let now=pad.piece().unwrap().lean;
    assert!(now>0.2,"{now}");
    assert!(pad.pull.is_none());
    s.click(&mut app,"Annuler");
    assert_eq!(app.pad.as_ref().unwrap().piece().unwrap().lean,0.,"one step back");
    // Choosing another part by its hook.
    s.click(&mut app,"Accrocher au corps…");
    let (o,k)=page(&s);
    let ear=app.pad.as_ref().unwrap().pieces()[3].hook;
    s.drag(&mut app,o+Vec2::new(ear[0],ear[1])*k,Vec2::new(6.,8.)*k);
    let pad=app.pad.as_ref().unwrap();
    assert!(pad.part==3&&(pad.pieces()[3].hook[1]-ear[1]-8.).abs()<1.5&&pad.pieces()[2].hook==chimera().pieces()[2].hook);
    s.click(&mut app,"Calculer la 3D");
    assert_eq!(app.pad.as_ref().unwrap().tab,2);
    let out=s.texts.iter().find(|t|t.0=="Écarter").unwrap().1.left_center()-Vec2::new(90.,0.);
    s.drag(&mut app,out,Vec2::new(20.,0.));
    let pad=app.pad.as_ref().unwrap();
    assert!(pad.trial.iter().any(|j|*j!=[0.;3])&&pad.preview.as_ref().unwrap().joint(pieces::FIRST+18)!=[0.;3]);
    s.click(&mut app,"Ajouter au dessin");
    s.size=Vec2::new(1500.,4200.);
    for _ in 0..3{s.play(&mut app,vec![]);}
    let bone=pieces::FIRST+18;
    assert_eq!(app.target().unwrap().objects[0].joint(bone),[0.;3],"only tried out");
    let out=s.texts.iter().find(|t|t.0=="Écarter").unwrap().1.left_center()-Vec2::new(90.,0.);
    s.drag(&mut app,out,Vec2::new(20.,0.));
    assert!(app.target().unwrap().objects[0].joint(bone)!=[0.;3]);
    s.click(&mut app,"Remettre les parties droites");
    assert_eq!(app.target().unwrap().objects[0].joint(bone),[0.;3]);
}

#[test]
fn part_pictures(){
    use crate::anatomy::{tube,Anatomy};
    let _=(tube,Anatomy::default());
    // A fish: a body, an eye, side fins and the flat tail of a dolphin.
    let mut fish=SketchPad::blank();
    let flow=pieces::flow;
    let body=flow(&[[40.,160.],[80.,140.],[140.,118.],[200.,118.],[250.,140.],[276.,164.],[250.,184.],[200.,200.],[140.,196.],[80.,176.],[40.,160.]]);
    let back=flow(&[[130.,124.],[136.,92.],[160.,76.],[172.,96.],[184.,122.],[130.,124.]]);
    let eye:Vec<[f32;2]>=(0..=24).map(|k|{let a=k as f32*0.2618;[238.+5.*a.cos(),150.+5.*a.sin()]}).collect();
    fish.start([vec![body,back,eye],vec![]],0,true);
    for (kind,hook,size) in [(pieces::FIN,[190.,176.],0.55),(pieces::TAIL,[52.,160.],0.5)]{
        fish.add_part(kind,pieces::ABOVE);
        let k=fish.part;
        let p=&mut fish.side.as_mut().unwrap().pieces[k];
        p.lines=Piece::sample(kind).unwrap();p.hook=hook;p.size=size;
    }
    let mut dragon=chimera();
    dragon.side.as_mut().unwrap().pieces.remove(2);
    let models=[dragon.object().unwrap(),fish.object().unwrap()];
    let half=std::f32::consts::FRAC_PI_2;
    let mut sheet=image::RgbaImage::new(1920,1080);
    for (r,o) in models.iter().enumerate(){for (i,(rot,a)) in [([0.,0.,0.],0.),([0.6,-0.3,0.],0.5),([half,-0.05,0.],0.),([0.,-1.5,0.],0.)].into_iter().enumerate(){
        let mut o=o.clone();
        o.rot=rot;o.pos=[480.,270.];o.size=if r==0{26.}else{24.};o.width=2.4;
        if a!=0.{for p in pieces::list(&o).to_vec(){pieces::write(&mut o,&p,pieces::controls(&p)[0],a);}}
        let tile=export::render_image(&Drawing{strokes:vec![],objects:vec![o]},&obj3d::Camera::default(),960);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,240,0,480,540).to_image(),i as i64*480,r as i64*540);
    }}
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/parts.png").unwrap();
}
