// Checks of the 3D scene: ground, camera, backdrops, and what hides what.
use super::motion_tests::{app,close,painted_rex,Screen};
use super::*;
use crate::stage::{self,Axis,Plane};
use obj3d::Camera;

fn grounded(id:&str,cam:&Camera)->Object3D{
    let mut o=Object3D::new(obj3d::find(id).unwrap(),[480.,300.],[40,43,56,255]);
    o.uid=crate::motion::new_uid();o.grounded=true;
    stage::settle(&mut o,cam);
    o
}
fn on_floor(o:&Object3D,cam:&Camera)->bool{stage::height(o,cam).unwrap().abs()<0.2}
/// Where a point of the sheet is in the window.
fn at(app:&App,q:[f32;2])->Pos2{
    let r=app.content_rect(app.last_view);
    r.min+Vec2::new(q[0],q[1])*(r.width()/CANVAS_W)
}
fn handle(app:&App,want:fn(&ObjDrag)->bool)->Pos2{
    let r=app.content_rect(app.last_view);
    app.obj_handles(r,r.width()/CANVAS_W).unwrap().1.into_iter().find(|h|want(&h.0)).unwrap().1
}

#[test]
fn the_ground_is_a_line_until_the_camera_rises(){
    let cam=Camera::stage();
    let g=stage::ground(&cam,None);
    assert_eq!(g.len(),1);
    assert!(g[0].pts.iter().all(|p|close(p[1],stage::GROUND,0.1))&&g[0].pts[0][0]<0.&&g[0].pts[1][0]>960.);
    // From the side it is still a line; from above it is a surface.
    let side=stage::ground(&Camera{yaw:1.2,..cam},None);
    assert!(side.len()==1&&side[0].pts.iter().all(|p|close(p[1],stage::GROUND,0.1)));
    assert!(stage::ground(&Camera{pitch:0.3,..cam},None).len()>20);
    // The untouched camera shows the world as it is.
    assert_eq!(cam.see([123.,45.,0.]),Some([123.,45.]));
    // The middle of the ground stays in place while the camera turns.
    let p=Camera{yaw:2.,pitch:0.7,..cam}.see([480.,stage::GROUND,0.]).unwrap();
    assert!(close(p[0],480.,0.1)&&close(p[1],stage::GROUND,0.1));
}

#[test]
fn every_model_stands_on_the_ground(){
    let cam=Camera::stage();
    for t in obj3d::builtin_templates(){
        let mut o=grounded(t.id,&cam);
        assert!(on_floor(&o,&cam),"{}",t.id);
        let b=o.bounds(&cam).unwrap();
        assert!(b[3]<stage::GROUND+12.,"{} {b:?}",t.id);
        o.rot[1]+=0.5;o.size*=1.4;stage::settle(&mut o,&cam);
        assert!(on_floor(&o,&cam),"{}",t.id);
    }
    let mut o=painted_rex();
    o.grounded=true;stage::settle(&mut o,&cam);
    assert!(on_floor(&o,&cam));
    let b=o.bounds(&cam).unwrap();
    assert!(close(b[3],stage::GROUND,5.),"{b:?}");
}

/// With a real pointer: sliding, lifting, dropping, turning.
#[test]
fn models_stick_to_the_ground_until_lifted(){
    let cam=Camera::stage();
    let mut rex=painted_rex();
    rex.grounded=true;stage::settle(&mut rex,&cam);
    let mut app=app(vec![vec![rex.clone()]]);
    let mut s=Screen::new(&mut app);
    let o=|app:&App|app.target().unwrap().objects[0].clone();
    // A wavering hand doesn't take it off the ground.
    let p=s.body(&app);s.drag(&mut app,p,Vec2::new(100.,-6.));
    assert!(o(&app).pos[0]>rex.pos[0]+60.&&on_floor(&o(&app),&cam)&&o(&app).grounded);
    // A clear upward move lifts it, coming back down puts it back.
    let p=s.body(&app);s.drag(&mut app,p,Vec2::new(0.,-120.));
    assert!(!o(&app).grounded&&stage::height(&o(&app),&cam).unwrap()>60.);
    let p=s.body(&app);s.drag(&mut app,p,Vec2::new(0.,200.));
    assert!(o(&app).grounded&&on_floor(&o(&app),&cam));
    // The green arrow does the same.
    let p=handle(&app,|h|*h==ObjDrag::Lift);s.drag(&mut app,p,Vec2::new(0.,-90.));
    assert!(!o(&app).grounded);
    app.do_undo();s.play(&mut app,vec![]);
    assert!(o(&app).grounded);
    // Turning: only around the vertical, unless asked otherwise.
    let p=handle(&app,|h|*h==ObjDrag::Rotate);s.drag(&mut app,p,Vec2::new(40.,30.));
    assert!(o(&app).rot[0]!=0.&&o(&app).rot[1]==0.&&on_floor(&o(&app),&cam));
    app.free_turn=true;
    let p=handle(&app,|h|*h==ObjDrag::Rotate);s.drag(&mut app,p,Vec2::new(40.,30.));
    assert!(o(&app).rot[1]!=0.&&on_floor(&o(&app),&cam));
    // Bigger: the feet stay where they are.
    let p=handle(&app,|h|matches!(h,ObjDrag::Scale{..}));s.drag(&mut app,p,Vec2::new(40.,30.));
    assert!(on_floor(&o(&app),&cam));
}

#[test]
fn seen_from_above_models_slide_on_the_ground(){
    let mut app=app(vec![vec![]]);
    let mut cam=Camera::stage();
    cam.pitch=0.6;cam.yaw=0.5;cam.horizon=270.;
    app.project.panels[0].camera=cam;
    app.project.panels[0].sketch.objects=vec![grounded("triceratops",&cam)];
    app.ready_models();
    let mut s=Screen::new(&mut app);
    let before=app.target().unwrap().objects[0].clone();
    let b=before.bounds(&cam).unwrap();
    // Somewhere on the model, away from the handles.
    let r=app.content_rect(app.last_view);
    let hs=app.obj_handles(r,r.width()/CANVAS_W).unwrap().1;
    let p=(1..100).map(|k|at(&app,[b[0]+(b[2]-b[0])*(k%10) as f32*0.1,b[1]+(b[3]-b[1])*(k/10) as f32*0.1]))
        .max_by(|p,q|{let far=|p:&Pos2|hs.iter().map(|h|h.1.distance(*p)).fold(f32::MAX,f32::min);far(p).total_cmp(&far(q))}).unwrap();
    s.drag(&mut app,p,Vec2::new(90.,-70.));
    let after=app.target().unwrap().objects[0].clone();
    assert!(close(after.pos[1],before.pos[1],0.2)&&after.depth<before.depth-40.);
    let (a,b)=(cam.see(before.place()).unwrap(),cam.see(after.place()).unwrap());
    let k=app.last_view.width()/CANVAS_W;
    assert!(close(b[0]-a[0],90./k,3.)&&close(b[1]-a[1],-70./k,3.),"{a:?} {b:?}");
}

/// The camera moves with its tool, or with the right button whatever the tool.
#[test]
fn the_camera_is_moved_on_the_sheet(){
    let mut app=app(vec![vec![painted_rex()]]);
    let mut s=Screen::new(&mut app);
    let model=app.target().unwrap().objects[0].clone();
    let start=app.panel().camera;
    s.click(&mut app,"📷 Scène");
    let c=at(&app,[700.,200.]);
    s.drag(&mut app,c,Vec2::new(-60.,40.));
    let cam=app.panel().camera;
    assert!(cam.yaw>0.1&&cam.pitch>0.1);
    assert!(app.target().unwrap().objects[0]==model);
    app.do_undo();assert!(app.panel().camera==start);
    app.tool=Tool::Pen;s.play(&mut app,vec![]);
    let press=|pressed:bool,pos:Pos2|egui::Event::PointerButton{pos,button:egui::PointerButton::Secondary,pressed,modifiers:Default::default()};
    s.play(&mut app,vec![egui::Event::PointerMoved(c)]);
    s.play(&mut app,vec![press(true,c)]);
    for k in 1..5{s.play(&mut app,vec![egui::Event::PointerMoved(c+Vec2::new(-15.,10.)*k as f32)]);}
    s.play(&mut app,vec![press(false,c+Vec2::new(-60.,40.))]);
    s.play(&mut app,vec![]);
    assert!(app.panel().camera.yaw>0.1);
    assert!(app.panel().sketch.strokes.is_empty());
    // Ready-made views.
    s.click(&mut app,"📷 Scène");
    s.click(&mut app,"En coupe");
    assert!(app.panel().camera.straight());
}

/// A backdrop is added with a button and painted with the pencil, then shows behind the model.
#[test]
fn backdrops_are_painted_behind_the_models(){
    let mut app=app(vec![vec![]]);
    let cam=app.panel().camera;
    app.project.panels[0].sketch.objects=vec![grounded("boite",&cam)];
    let mut s=Screen::new(&mut app);
    s.click(&mut app,"📷 Scène");
    s.click(&mut app,"✚ Fond X (de face)");
    s.click(&mut app,"✚ Fond Y (de côté)");
    assert_eq!(app.panel().decor.len(),2);
    // Transparent: nothing has changed in the picture.
    let shot=|app:&App|{let p=app.panel();export::render_scene(&p.sketch,&p.camera,&p.decor,960)};
    let empty={let p=app.panel();export::render_scene(&p.sketch,&p.camera,&[],960)};
    assert!(shot(&app)==empty);
    app.pen_size=30.;app.color=Color32::from_rgb(200,30,30);
    let ids:Vec<u64>=app.panel().decor.iter().map(|p|p.id).collect();
    for (k,id) in ids.iter().enumerate(){
        app.paint_plane(*id);for _ in 0..2{s.play(&mut app,vec![]);}
        let p=at(&app,[250.,440.]);s.drag(&mut app,p,Vec2::new(400.,0.));
        let d=&app.panel().decor[k];
        assert_eq!(d.strokes.len(),1,"{k}");
        assert!(d.strokes[0].pts.len()>3&&d.strokes[0].width>40.);
        assert!(app.panel().sketch.strokes.is_empty()&&app.panel().camera==cam);
        s.click(&mut app,"✔ Terminer");
        assert!(app.on_plane.is_none()&&app.work_cam.is_none());
    }
    // The band passes behind the cube: beside it, not over it.
    app.project.panels[0].decor.truncate(1);
    let v=app.panel().decor[0].strokes[0].pts[0][1];
    let q=cam.see([480.,v,app.panel().decor[0].at]).unwrap();
    let b=app.panel().sketch.objects[0].bounds(&cam).unwrap();
    assert!(q[1]>b[1]&&q[1]<b[3],"{q:?} {b:?}");
    let im=shot(&app);
    let red=|im:&image::RgbaImage,x:f32,y:f32|{let p=im.get_pixel(x as u32,y as u32).0;p[0]>150&&p[1]<90};
    assert!(red(&im,b[0]-12.,q[1]),"beside");
    assert!(!red(&im,(b[0]+b[2])*0.5+3.,q[1])||!red(&im,(b[0]+b[2])*0.5-9.,q[1]),"behind");
    // Nearer than the cube, it hides it where it is painted.
    app.project.panels[0].decor[0].at=-200.;
    let q=cam.see([480.,v,-200.]).unwrap();
    // Only where the cube itself is: its outline is narrower than its frame.
    let cube=app.panel().sketch.objects[0].clone();
    let on:Vec<f32>=(0..80).map(|k|b[0]+(b[2]-b[0])*(k as f32+0.5)/80.).filter(|x|[-4.,0.,4.].iter().all(|d|cube.hit([x+d,q[1]],&cam).is_some())).collect();
    assert!(on.len()>30,"{}",on.len());
    let covered=|im:&image::RgbaImage|on.iter().filter(|x|red(im,**x,q[1])).count();
    assert!(covered(&shot(&app))==on.len(),"in front");
    // Its transparent part lets the cube be seen, as if nothing were there.
    let bare={let p=app.panel();export::render_scene(&p.sketch,&p.camera,&[],960)};
    let above=(q[1]-app.panel().decor[0].strokes[0].width) as u32;
    assert!(above as f32>b[1]+30.);
    let dark=|im:&image::RgbaImage|(b[1] as u32..above).flat_map(|y|(b[0] as u32..b[2] as u32).map(move |x|(x,y))).filter(|(x,y)|im.get_pixel(*x,*y).0[0]<120).count();
    assert!(dark(&bare)>50&&dark(&bare)==dark(&shot(&app)),"{} {}",dark(&bare),dark(&shot(&app)));
    // Moved back behind the cube, or the cube moved before it, it is hidden again.
    app.project.panels[0].decor[0].at=150.;
    assert_eq!(covered(&shot(&app)),0);
    app.project.panels[0].decor[0].at=-200.;
    let mut near=cube.clone();near.depth=260.;
    let q=cam.see([480.,v,-200.]).unwrap();
    let im=export::render_scene(&Drawing{strokes:vec![],objects:vec![near.clone()]},&cam,&app.panel().decor,960);
    let n=near.bounds(&cam).unwrap();
    let seen=(n[0] as u32+20..n[2] as u32-20).filter(|x|near.hit([*x as f32,q[1]],&cam).is_some());
    let (all,hidden)=seen.fold((0,0),|a,x|(a.0+1,a.1+red(&im,x as f32,q[1]) as u32));
    assert!(all>30&&hidden==0,"{all} {hidden}");
    // The eraser takes the paint off.
    app.project.panels[0].decor[0].at=300.;
    app.paint_plane(ids[0]);app.tool=Tool::Eraser;app.eraser_size=60.;
    for _ in 0..2{s.play(&mut app,vec![]);}
    let p=at(&app,[200.,440.]);s.drag(&mut app,p,Vec2::new(700.,0.));
    assert!(app.panel().decor[0].strokes.iter().map(|s|s.pts.len()).sum::<usize>()<4);
}

/// The bottom of every backdrop lies on a line of the ground, wherever it is moved.
#[test]
fn backdrops_follow_the_grid(){
    let cam=Camera{pitch:0.5,yaw:0.3,horizon:270.,..Camera::stage()};
    let grid=stage::ground(&cam,None);
    let on_line=|p:&Plane|{
        let f=p.frame(&cam);
        // The two ends of the bottom edge, on the same line of the grid.
        grid.iter().any(|l|{
            let (a,b)=(l.pts[0],l.pts[l.pts.len()-1]);
            let n=(b[0]-a[0]).hypot(b[1]-a[1]);
            f[..2].iter().all(|q|((b[0]-a[0])*(q[1]-a[1])-(b[1]-a[1])*(q[0]-a[0])).abs()/n<0.6)
        })
    };
    let mut decor=vec![];
    for axis in [Axis::X,Axis::Y,Axis::Y,Axis::X,Axis::Y,Axis::Y,Axis::X]{
        let p=Plane::new(axis,&decor);
        assert!(on_line(&p),"{axis:?} {}",p.at);
        decor.push(p);
    }
    // Those made before are put back on the line next to them.
    let mut old=Project::empty();
    let mut y=Plane::new(Axis::Y,&[]);y.at=60.;
    let mut moved=y.clone();moved.at=333.;
    old.panels[0].decor=vec![y,moved];
    stage::upgrade(&mut old);
    assert_eq!(old.panels[0].decor[0].at,80.);
    assert_eq!(old.panels[0].decor[1].at,333.);
    // With the slider: from square to square.
    let mut app=app(vec![vec![]]);
    let mut s=Screen::new(&mut app);
    s.click(&mut app,"📷 Scène");
    s.click(&mut app,"✚ Fond Y (de côté)");
    let at=s.texts.iter().find(|t|t.0=="Place (axe X)").unwrap().1;
    let was=app.panel().decor[0].at;
    s.drag(&mut app,Pos2::new(at.min.x-130.,at.center().y),Vec2::new(17.,0.));
    let now=app.panel().decor[0].at;
    assert!(now!=was&&((now-480.)/stage::CELL).fract()==0.,"{was} {now}");
}

/// A broad path that turns on the ground keeps clean edges: nothing sticks out of its true shape.
#[test]
fn broad_paint_lies_flat(){
    let cam=Camera{pitch:0.3,yaw:0.6,horizon:270.,..Camera::stage()};
    let mut p=Plane::new(Axis::Floor,&[]);
    let path:Vec<[f32;2]>=(0..=30).map(|i|{let z=-300.+i as f32*30.;[420.+90.*(z*0.006).sin(),z]}).collect();
    p.strokes=vec![crate::model::Stroke{pts:path.clone(),color:[200,30,30,255],width:120.}];
    let im=export::render_scene(&Drawing::default(),&cam,&[p.clone()],960);
    let (mut inside,mut wrong)=(0,0);
    for y in (4..536).step_by(4){for x in (4..956).step_by(4){
        let q=im.get_pixel(x,y).0;
        let red=q[0]>150&&q[1]<90;
        let Some((uv,_))=p.hit([x as f32+0.5,y as f32+0.5],&cam) else{assert!(!red,"{x} {y}");continue};
        let far=path.windows(2).map(|w|{
            let (d,e)=([w[1][0]-w[0][0],w[1][1]-w[0][1]],[uv[0]-w[0][0],uv[1]-w[0][1]]);
            let t=((d[0]*e[0]+d[1]*e[1])/(d[0]*d[0]+d[1]*d[1])).clamp(0.,1.);
            (e[0]-d[0]*t).hypot(e[1]-d[1]*t)
        }).fold(f32::MAX,f32::min);
        if far<54.{inside+=1;if !red{wrong+=1;}}
        if far>66.&&red{wrong+=1;}
    }}
    assert!(inside>800&&wrong==0,"{inside} {wrong}");
}

/// Drawing on the ground and on a ceiling, with the pencil.
#[test]
fn the_ground_and_the_ceiling_are_painted(){
    let mut app=app(vec![vec![]]);
    let cam=app.panel().camera;
    app.project.panels[0].sketch.objects=vec![grounded("boite",&cam)];
    let mut s=Screen::new(&mut app);
    app.pen_size=20.;app.color=Color32::from_rgb(200,30,30);
    s.click(&mut app,"📷 Scène");
    s.click(&mut app,"🖌 Dessiner sur le sol");
    assert!(app.on_plane.is_some()&&app.tool==Tool::Pen);
    let c=at(&app,[400.,270.]);s.drag(&mut app,c,Vec2::new(150.,0.));
    s.click(&mut app,"✔ Terminer");
    s.click(&mut app,"🖌 Dessiner sur le sol");
    s.click(&mut app,"✔ Terminer");
    assert_eq!(app.panel().decor.len(),1,"one ground only");
    s.click(&mut app,"✚ Plafond");
    let id=app.panel().decor[1].id;
    app.paint_plane(id);for _ in 0..2{s.play(&mut app,vec![]);}
    let c=at(&app,[400.,270.]);s.drag(&mut app,c,Vec2::new(150.,0.));
    s.click(&mut app,"✔ Terminer");
    let d=app.panel().decor.clone();
    assert!(d.iter().all(|p|p.strokes.len()==1&&p.strokes[0].pts.len()>3)&&app.panel().camera==cam);
    let red=|d:&[Plane],cam:&Camera|{
        let im=export::render_scene(&Drawing::default(),cam,d,960);
        im.enumerate_pixels().filter(|(_,_,p)|p.0[0]>150&&p.0[1]<90).map(|(_,y,_)|y).collect::<Vec<_>>()
    };
    // Level with the ground, its paint is not seen; the ceiling is, above.
    assert!(red(&d[..1],&cam).is_empty());
    let top=red(&d[1..],&cam);
    assert!(!top.is_empty()&&top.iter().all(|y|(*y as f32)<stage::GROUND-100.));
    // From higher up the ground shows, flattened by the perspective.
    let up=Camera{pitch:0.3,horizon:270.,..cam};
    let low=red(&d[..1],&up);
    let tall=low.iter().max().unwrap()-low.iter().min().unwrap();
    let above=red(&d[..1],&Camera{pitch:std::f32::consts::FRAC_PI_2,horizon:270.,..cam});
    let full=above.iter().max().unwrap()-above.iter().min().unwrap();
    assert!(tall>4&&(tall as f32)<full as f32*0.75,"{tall} {full}");
    // The ground stays under the feet when the box is seen from above.
    let mut p=d[0].clone();p.fill=Some([200,30,30,255]);
    let o=&app.panel().sketch.objects;
    let b=o[0].bounds(&up).unwrap();
    let im=export::render_scene(&Drawing{strokes:vec![],objects:o.clone()},&up,&[p],960);
    let q=im.get_pixel(((b[0]+b[2])*0.5+4.) as u32,((b[1]+b[3])*0.5+4.) as u32).0;
    assert!(q[1]>90||q[0]<150,"{q:?}");
    // Undo takes the ceiling's paint away, and a saved project finds everything again.
    let text=serde_json::to_string(&d).unwrap();
    assert!(serde_json::from_str::<Vec<Plane>>(&text).unwrap()==d);
}

/// On the sheet: the set, then its edges, then the image before, then the models.
#[test]
fn the_set_hides_neither_the_onion_skin_nor_the_models(){
    let mut app=app(vec![vec![]]);
    let cam=Camera{yaw:0.6,pitch:0.3,horizon:270.,..Camera::stage()};
    app.project.panels[0].camera=cam;
    app.project.panels[0].sketch.objects=vec![grounded("boite",&cam)];
    let mut sky=Plane::new(Axis::X,&[]);sky.fill=Some([1,2,250,255]);
    app.project.panels[0].decor=vec![sky];
    app.mode=Mode::Animation;app.show_guide=false;
    app.add_frame(false);app.add_frame(false);app.sel_frame=1;
    let o=app.project.panels[0].sketch.objects.clone();
    for f in &mut app.project.panels[0].frames{f.drawing.objects=o.clone();}
    app.project.panels[0].frames[1].drawing.objects[0].pos[0]+=60.;
    app.tool=Tool::Scene;
    let mut s=Screen::new(&mut app);
    s.play(&mut app,vec![]);
    let sheet=app.last_view;
    let last=|want:&dyn Fn(&egui::Shape)->bool|s.shapes.iter().rposition(|(clip,s)|sheet.expand(1.).contains_rect(*clip)&&want(s));
    let first=|want:&dyn Fn(&egui::Shape)->bool|s.shapes.iter().position(|(clip,s)|sheet.expand(1.).contains_rect(*clip)&&want(s));
    let fill=|c:Color32|move |s:&egui::Shape|matches!(s,egui::Shape::Path(p) if p.fill==c);
    let ink=|c:Color32|move |s:&egui::Shape|match s{
        egui::Shape::Path(p)=>p.stroke.color==egui::epaint::ColorMode::Solid(c),
        egui::Shape::LineSegment{stroke,..}=>stroke.color==c,
        _=>false};
    let sky=last(&fill(Color32::from_rgb(1,2,250))).expect("sky");
    let edge=last(&ink(GUIDE_TINT.gamma_multiply(0.8))).expect("edge");
    let old=ink(tint_color(o[0].color,Some(PREV_TINT),0.4));
    let (onion,onion_end)=(first(&old).expect("onion"),last(&old).unwrap());
    let model=first(&fill(Color32::WHITE)).expect("model");
    assert!(sky<edge&&edge<onion&&onion_end<model,"{sky} {edge} {onion} {onion_end} {model}");
}

/// A backdrop in front of a model hides it, and the image before too, but only what is behind it.
#[test]
fn a_backdrop_hides_what_is_behind_it(){
    let mut app=app(vec![vec![]]);
    let cam=app.panel().camera;
    let (mut far,mut near)=(grounded("boite",&cam),grounded("boite",&cam));
    far.depth=-300.;near.depth=100.;near.uid+=1;
    let mut bush=Plane::new(Axis::X,&[]);bush.at=0.;bush.fill=Some([1,2,250,255]);
    app.project.panels[0].decor=vec![bush];
    app.mode=Mode::Animation;app.show_guide=false;
    app.add_frame(false);app.add_frame(false);app.sel_frame=1;
    for f in &mut app.project.panels[0].frames{f.drawing.objects=vec![far.clone(),near.clone()];}
    app.tool=Tool::Scene;
    let mut s=Screen::new(&mut app);
    s.play(&mut app,vec![]);
    let sheet=app.last_view.expand(1.);
    let list:Vec<&egui::Shape>=s.shapes.iter().filter(|(c,_)|sheet.contains_rect(*c)).map(|x|&x.1).collect();
    let old=tint_color(far.color,Some(PREV_TINT),0.4);
    let of=|want:&dyn Fn(&egui::Shape)->bool|list.iter().enumerate().filter(|(_,s)|want(s)).map(|x|x.0).collect::<Vec<_>>();
    let line=|c:Color32|move |s:&egui::Shape|match s{
        egui::Shape::Path(p)=>p.stroke.color==egui::epaint::ColorMode::Solid(c),
        egui::Shape::LineSegment{stroke,..}=>stroke.color==c,
        _=>false};
    let wall=of(&|s|matches!(s,egui::Shape::Path(p) if p.fill==Color32::from_rgb(1,2,250)));
    assert_eq!(wall.len(),1);
    let onion=of(&line(old));
    let edge=of(&line(GUIDE_TINT.gamma_multiply(0.8)));
    let ink=of(&line(tint_color(far.color,None,1.)));
    for l in [&onion,&ink]{assert!(l.iter().any(|i|*i<wall[0])&&l.iter().any(|i|*i>wall[0]),"{l:?} {wall:?}");}
    assert!(edge.iter().all(|i|*i>wall[0])&&!edge.is_empty());
    // The near one is drawn over its own onion skin.
    assert!(onion.iter().max()<ink.iter().max());
}

/// Zooming enlarges the picture around its middle, and everything still answers to the pointer.
#[test]
fn the_camera_zooms(){
    let far=Camera{yaw:0.6,pitch:0.3,horizon:270.,..Camera::stage()};
    let near=Camera{zoom:2.5,..far};
    for p in [[480.,440.,0.],[300.,200.,300.],[700.,400.,-150.]]{
        let (a,b)=(far.see(p).unwrap(),near.see(p).unwrap());
        assert!(close(b[0]-480.,(a[0]-480.)*2.5,0.1)&&close(b[1]-270.,(a[1]-270.)*2.5,0.1));
        // Back from the sheet to the world.
        let g=stage::level(near.see([p[0],440.,p[2]]).unwrap(),440.,&near).unwrap();
        assert!(close(g[0],p[0],0.5)&&close(g[2],p[2],0.5),"{g:?}");
    }
    let o=grounded("boite",&far);
    let (a,b)=(o.bounds(&far).unwrap(),o.bounds(&near).unwrap());
    assert!(close(b[2]-b[0],(a[2]-a[0])*2.5,3.)&&close(b[3]-b[1],(a[3]-a[1])*2.5,3.),"{a:?} {b:?}");
    let c=[(b[0]+b[2])*0.5,(b[1]+b[3])*0.5];
    assert!(o.hit(c,&near).is_some()&&o.hit([b[2]+15.,c[1]],&near).is_none());
    // Half way between two cameras, in even steps; an older project isn't zoomed.
    assert!(close(far.mix(&Camera{zoom:4.,..far},0.5).zoom,2.,0.001));
    assert_eq!(serde_json::from_str::<Camera>(r#"{"focal_mm":35.0}"#).unwrap().zoom,1.);

    // With the wheel: one step to undo, the sheet itself doesn't move.
    let mut app=app(vec![vec![grounded("boite",&Camera::stage())]]);
    let mut s=Screen::new(&mut app);
    s.click(&mut app,"📷 Scène");
    let start=app.panel().camera;
    let q=at(&app,[600.,300.]);
    let wheel=|s:&mut Screen,app:&mut App|{
        s.play(app,vec![egui::Event::PointerMoved(q)]);
        for _ in 0..3{s.play(app,vec![egui::Event::MouseWheel{unit:egui::MouseWheelUnit::Point,source:egui::MouseWheelSource::Wheel,delta:Vec2::new(0.,60.),phase:egui::TouchPhase::Move,modifiers:Default::default()}]);}
        for _ in 0..8{s.play(app,vec![]);}
    };
    wheel(&mut s,&mut app);
    let zoomed=app.panel().camera;
    assert!(zoomed.zoom>1.2&&Camera{zoom:1.,..zoomed}==start&&app.view_zoom==1.,"{}",zoomed.zoom);
    app.do_undo();assert!(app.panel().camera==start);
    // Zoomed, a model still follows the pointer.
    app.project.panels[0].camera.zoom=2.;
    app.tool=Tool::Object;app.ready_models();
    for _ in 0..2{s.play(&mut app,vec![]);}
    let cam=app.panel().camera;
    let before=cam.see(app.target().unwrap().objects[0].place()).unwrap();
    // Somewhere on the model, away from the handles.
    let o=app.target().unwrap().objects[0].clone();
    let b=o.bounds(&cam).unwrap();
    let r=app.content_rect(app.last_view);
    let hs=app.obj_handles(r,r.width()/CANVAS_W).unwrap().1;
    let p=(0..400).map(|k|[b[0]+(b[2]-b[0])*(k%20) as f32*0.05,b[1]+(b[3]-b[1])*(k/20) as f32*0.05]).filter(|q|o.hit(*q,&cam).is_some()).map(|q|at(&app,q))
        .max_by(|p,q|{let far=|p:&Pos2|hs.iter().map(|h|h.1.distance(*p)).fold(f32::MAX,f32::min);far(p).total_cmp(&far(q))}).unwrap();
    s.drag(&mut app,p,Vec2::new(80.,0.));
    let after=cam.see(app.target().unwrap().objects[0].place()).unwrap();
    let k=app.last_view.width()/CANVAS_W;
    assert!(close(after[0]-before[0],80./k,3.),"{before:?} {after:?}");
    // A ready-made view shows the whole scene again.
    s.click(&mut app,"📷 Scène");s.click(&mut app,"En coupe");
    assert_eq!(app.panel().camera.zoom,1.);
}

/// Crossing backdrops: each part is hidden, or not, by the other one.
#[test]
fn crossing_backdrops_part_each_other(){
    let mut cam=Camera::stage();
    cam.yaw=0.6;cam.pitch=0.3;cam.horizon=270.;cam.ground_line=false;
    let mut a=Plane::new(Axis::X,&[]);a.at=0.;a.fill=Some([200,0,0,255]);
    let mut b=Plane::new(Axis::Y,&[]);b.at=480.;b.fill=Some([0,0,200,255]);
    let d=Drawing::default();
    let one=export::render_scene(&d,&cam,&[a.clone(),b.clone()],960);
    let two=export::render_scene(&d,&cam,&[b,a],960);
    let differ=one.pixels().zip(two.pixels()).filter(|(a,b)|(0..3).any(|k|a.0[k].abs_diff(b.0[k])>60)).count();
    assert!(differ<400,"{differ}");
    // The camera has turned to the right side: the right of X and the front of Y are near.
    let look=|p:[f32;3]|{let q=cam.see(p).unwrap();one.get_pixel(q[0] as u32,q[1] as u32).0};
    assert!(look([600.,380.,0.])[0]>150,"{:?}",look([600.,380.,0.]));
    assert!(look([480.,380.,-120.])[2]>150,"{:?}",look([480.,380.,-120.]));
}

/// Projects from before look the same, and get a ground under their models.
#[test]
fn older_projects_get_a_ground_without_moving(){
    let mut p=Project::empty();
    let mut a=painted_rex();a.depth=-200.;
    let mut b=Object3D::new(obj3d::find("triceratops").unwrap(),[650.,300.],[40,43,56,255]);b.depth=60.;
    p.panels[0].camera=Camera{horizon:200.,..Default::default()};
    let old=p.panels[0].camera;
    // As it used to be: the place was the one seen on the sheet.
    let seen=[a.pos,b.pos];
    p.panels[0].sketch.objects=vec![a,b];
    stage::upgrade(&mut p);
    let q=&p.panels[0];
    assert!(q.camera.ground.is_some()&&!q.camera.ground_line&&!q.camera.opaque&&q.camera.horizon==old.horizon);
    for (o,s) in q.sketch.objects.iter().zip(seen){
        let v=q.camera.see(o.place()).unwrap();
        assert!(close(v[0],s[0],0.1)&&close(v[1],s[1],0.1),"{v:?} {s:?}");
    }
    let once=q.sketch.objects.clone();
    stage::upgrade(&mut p);
    assert!(p.panels[0].sketch.objects==once);
    // A project of one's own can be compared too: CROQUADE_PROJET=file.anim.json
    if let Some(f)=std::env::var_os("CROQUADE_PROJET"){
        let mut p:Project=serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        crate::motion::unfold(&mut p).unwrap();
        let shot=|p:&Project,i:usize|export::render_scene(&p.panels[i].sketch,&p.panels[i].camera,&p.panels[i].decor,960);
        let before:Vec<_>=(0..p.panels.len()).map(|i|shot(&p,i)).collect();
        stage::upgrade(&mut p);
        for (i,b) in before.iter().enumerate(){
            assert!(shot(&p,i)==*b,"case {}",i+1);
            println!("case {}: ground {:?}, standing {:?}",i+1,p.panels[i].camera.ground,p.panels[i].sketch.objects.iter().map(|o|o.grounded).collect::<Vec<_>>());
        }
    }
}

/// The set is saved, copied to the next case, and the camera travels between two cases.
#[test]
fn the_set_follows_the_story(){
    let mut app=app(vec![vec![painted_rex()]]);
    app.add_plane(Axis::X);
    app.project.panels[0].decor[0].strokes.push(Stroke{pts:vec![[100.,200.],[300.,220.]],color:[1,2,3,255],width:9.});
    app.add_panel();
    assert!(app.project.panels[1].decor==app.project.panels[0].decor);
    app.project.panels[1].camera.yaw=1.;app.project.panels[1].camera.pitch=0.4;
    let seq=app.project.animatic_sequence();
    let yaw=|i:usize|app.project.camera_for(seq[i]).yaw;
    assert!(yaw(0)==0.&&yaw(12)>0.3&&yaw(12)<0.7&&yaw(23)>0.8&&yaw(24)==1.);
    let text=serde_json::to_string(&crate::motion::fold(&app.project)).unwrap();
    let mut back:Project=serde_json::from_str(&text).unwrap();
    crate::motion::unfold(&mut back).unwrap();
    assert!(back.panels==app.project.panels);
    let undo=crate::motion::Snapshot::take(&app.project,None).open();
    assert!(undo.panels==app.project.panels);
}

/// Between two poses on the ground, bent legs don't lift the feet.
#[test]
fn walking_stays_on_the_ground(){
    let cam=Camera::stage();
    let mut a=painted_rex();a.grounded=true;stage::settle(&mut a,&cam);
    let mut b=a.clone();b.pos[0]+=300.;b.size*=1.5;b.rot[0]=0.8;b.set_joint(8,[0.,0.,0.7]);
    stage::settle(&mut b,&cam);
    for k in 1..8{
        let o=crate::motion::between(&a,&b,k as f32/8.,0.);
        assert!(o.grounded&&on_floor(&o,&cam),"{k} {:?}",stage::height(&o,&cam));
    }
    assert!(close(stage::height(&crate::motion::between(&a,&b,0.5,80.),&cam).unwrap(),80.,0.5));
}
