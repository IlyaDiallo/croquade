// Checks of the movement tools: poses, images between them, changes for every image.
use super::*;

pub(super) fn painted_rex()->Object3D{
    let mut pad=SketchPad::blank();
    pad.open(&Object3D::new(obj3d::find("trex").unwrap(),[480.,270.],[40,43,56,255]),None);
    pad.try_brushes();
    pad.generate();
    let mut o=pad.preview.unwrap();
    o.uid=crate::motion::new_uid();
    o.pos=[250.,300.];o.size*=0.6;o.rot=[0.;3];
    o
}
pub(super) fn app(sketches:Vec<Vec<Object3D>>)->App{
    let mut p=Project::empty();
    p.panels=sketches.into_iter().enumerate().map(|(i,objects)|{let mut q=Panel::new(i+1);q.sketch.objects=objects;q}).collect();
    App::with(p,String::new(),None,false)
}
pub(super) fn close(a:f32,b:f32,e:f32)->bool{(a-b).abs()<e}

/// Two poses made with a real pointer, then the images between them.
#[test]
fn models_move_without_being_redrawn(){
    let rex=painted_rex();
    let mut app=app(vec![vec![rex.clone()]]);
    app.mode=Mode::Animation;app.tool=Tool::Object;
    app.add_pose();
    assert_eq!((app.panel().frames.len(),app.sel_frame),(2,1));
    app.select_obj(0);
    let ctx=egui::Context::default();
    let mut time=0.;
    let mut play=|app:&mut App,events:Vec<egui::Event>|{
        time+=0.05;
        let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(960.,540.))),time:Some(time),events,..Default::default()};
        let mut out=ctx.run_ui(input,|ui|{
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui,|ui|app.canvas(ui,Vec2::new(960.,540.)));
        });
        out.textures_delta.clear();
    };
    let mut drag=|app:&mut App,a:Pos2,d:Vec2|{
        let press=|pos:Pos2,pressed:bool|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
        play(app,vec![]);
        play(app,vec![egui::Event::PointerMoved(a)]);
        play(app,vec![press(a,true)]);
        for k in 1..=5{play(app,vec![egui::Event::PointerMoved(a+d*k as f32/5.)]);}
        play(app,vec![press(a+d,false)]);
        play(app,vec![]);
    };
    // The middle of the body, away from every handle.
    let cam=app.panel().camera;
    let b=rex.bounds(&cam).unwrap();
    drag(&mut app,Pos2::new(b[0]+(b[2]-b[0])*0.3,b[1]+8.),Vec2::new(400.,-40.));
    let x=|app:&App,i:usize|app.panel().frames[i].drawing.objects[0].pos;
    assert!(close(x(&app,1)[0],650.,3.)&&close(x(&app,1)[1],260.,3.),"{:?}",x(&app,1));
    assert_eq!(x(&app,0),[250.,300.]);
    // The images between the two, in order, with the same look.
    app.motion=crate::motion::Motion{count:7,rhythm:0,arc:50.,drawn:false};
    assert_eq!(app.make_motion(),Some(7));
    assert_eq!((app.panel().frames.len(),app.sel_frame),(9,8));
    for i in 1..9{assert!(x(&app,i)[0]>x(&app,i-1)[0]+40.);}
    assert!(close(x(&app,4)[0],450.,3.)&&close(x(&app,4)[1],230.,3.),"{:?}",x(&app,4));
    assert!(app.panel().frames[1..8].iter().all(|f|f.auto&&f.drawing.objects[0].paint==rex.paint));
    // From any image between them, the movement is calculated again, not doubled.
    app.sel_frame=3;app.motion.count=4;app.motion.arc=0.;
    app.make_motion();
    assert_eq!(app.panel().frames.len(),6);
    // An image placed by hand in the middle becomes a pose of its own.
    app.sel_frame=2;app.select_obj(0);
    let before=app.panel().frames[2].drawing.objects[0].clone();
    let b=before.bounds(&cam).unwrap();
    drag(&mut app,Pos2::new(b[0]+(b[2]-b[0])*0.3,b[1]+8.),Vec2::new(0.,60.));
    assert!(!app.panel().frames[2].auto&&app.panel().frames[3].auto);
    assert_eq!(crate::motion::segment(&app.panel().frames,2),Some((0,2)));
    assert_eq!(crate::motion::segment(&app.panel().frames,3),Some((2,5)));
    // Moving with the images that follow shifts all of them.
    app.follow=true;
    let old:Vec<_>=(0..6).map(|i|x(&app,i)).collect();
    let b=app.panel().frames[2].drawing.objects[0].bounds(&cam).unwrap();
    drag(&mut app,Pos2::new(b[0]+(b[2]-b[0])*0.3,b[1]+8.),Vec2::new(20.,0.));
    for i in 0..6{assert!(close(x(&app,i)[0]-old[i][0],if i<2{0.}else{20.},1.),"{i}");}
    // Undo goes back through every step.
    while !app.undo.is_empty(){app.do_undo();}
    assert!(app.panel().frames.is_empty());
    while !app.redo.is_empty(){app.do_redo();}
    assert_eq!(app.panel().frames.len(),6);
    assert!(close(x(&app,5)[0],old[5][0]+20.,1.));
}

/// From one case of the storyboard to the next, for the planned length.
#[test]
fn models_go_from_one_case_to_the_next(){
    let rex=painted_rex();
    let mut app=app(vec![vec![rex.clone()]]);
    // A new case starts with the same models; without the option it is blank.
    app.add_panel();
    assert_eq!(app.panel().sketch.objects,vec![rex.clone()]);
    app.keep_objects=false;app.add_panel();
    assert!(app.panel().sketch.is_empty());
    app.sel_panel=0;
    assert!(app.next_case_problem().is_some(),"nothing moves yet");
    {
        let o=&mut app.project.panels[1].sketch.objects[0];
        o.pos=[720.,330.];o.size*=1.5;o.rot[0]=0.6;o.set_joint(2,[0.,0.,0.5]);
    }
    assert!(app.next_case_problem().is_none());
    app.project.panels[0].duration=1.;
    app.motion.arc=80.;
    app.motion_to_next_case();
    let frames=&app.panel().frames;
    assert_eq!(app.panel().animated_images(),app.panel().planned_images(app.project.fps));
    let last=&frames.last().unwrap().drawing.objects[0];
    assert!(crate::motion::Pose::of(last)==crate::motion::Pose::of(&app.project.panels[1].sketch.objects[0]));
    assert_eq!(frames[0].drawing.objects,vec![rex.clone()]);
    // Calculating again keeps the length of the scene.
    let n=app.panel().frames.len();
    app.sel_frame=4;app.follow_part();app.make_motion();
    assert_eq!(app.panel().frames.len(),n);
    let frames=&app.panel().frames;
    // A picture of the way, for the eye.
    let cam=app.panel().camera;
    let mut all=Drawing::default();
    for i in [0,3,6,8,11]{all.objects.push(frames[i].drawing.objects[0].clone());}
    let _=std::fs::create_dir_all("shots");
    export::render_image(&all,&cam,1440).save("shots/mouvement.png").unwrap();
    // A retouch of the model reaches every image without moving any.
    let mut red=app.panel().frames[5].drawing.objects[0].clone();
    red.paint.clear();red.color=[200,0,0,255];
    let poses:Vec<_>=app.panel().frames.iter().map(|f|crate::motion::Pose::of(&f.drawing.objects[0])).collect();
    assert_eq!(crate::motion::wear_everywhere(&mut app.project,&red),app.panel().frames.len()+2);
    for (f,p) in app.panel().frames.iter().zip(&poses){
        let o=&f.drawing.objects[0];
        assert!(o.paint.is_empty()&&o.color==red.color&&crate::motion::Pose::of(o)==*p);
    }
}

/// Bent joints and half turns go the short way.
#[test]
fn poses_blend_smoothly(){
    let mut a=Object3D::new(obj3d::find("studio_adulte").unwrap(),[100.,200.],[0,0,0,255]);
    let mut b=a.clone();
    a.rot[0]=3.;b.rot[0]=-3.;
    a.set_joint(5,[0.2,0.1,-0.4]);b.set_joint(5,[-0.3,0.4,0.9]);
    let same=|a:obj3d::V3,b:obj3d::V3|{
        let (p,q)=(obj3d::euler(a),obj3d::euler(b));
        (0..3).all(|i|(0..3).all(|j|close(p[i][j],q[i][j],1e-3)))
    };
    let mut last=a.clone();
    for k in 0..=20{
        let o=crate::motion::between(&a,&b,k as f32/20.,0.);
        assert!((o.rot[0]-last.rot[0]).abs()<0.1);
        let r=obj3d::mm(&obj3d::euler(o.joint(5)),&obj3d::transpose(&obj3d::euler(last.joint(5))));
        assert!(r[0][0]+r[1][1]+r[2][2]>2.97,"no jump at {k}");
        last=o;
    }
    assert!(same(crate::motion::between(&a,&b,0.,0.).joint(5),a.joint(5))&&same(last.joint(5),b.joint(5)));
}

/// A long scene of a painted model stays light: history, file and screen.
#[test]
fn long_scenes_stay_light(){
    let rex=painted_rex();
    let mut end=rex.clone();end.pos[0]=800.;end.set_joint(3,[0.,0.,0.4]);
    let mut app=app(vec![vec![rex],vec![end]]);
    app.project.panels[0].duration=8.;
    app.motion_to_next_case();
    assert_eq!(app.panel().frames.len(),96);
    let plain=serde_json::to_string(&app.project).unwrap().len();
    let clock=std::time::Instant::now();
    let text=serde_json::to_string(&crate::motion::fold(&app.project)).unwrap();
    let mut back:Project=serde_json::from_str(&text).unwrap();
    crate::motion::unfold(&mut back).unwrap();
    println!("file: {} kB instead of {} kB, {:.0} ms",text.len()/1000,plain/1000,clock.elapsed().as_secs_f32()*1000.);
    assert!(back==app.project&&text.len()*8<plain);
    // Unchanged images are shared between the steps of the history.
    let clock=std::time::Instant::now();
    app.push_undo();app.push_undo();
    println!("two undo steps: {:.1} ms",clock.elapsed().as_secs_f32()*1000.);
    let n=app.undo.len();
    let shared=app.undo[n-1].panels[0].frames.iter().zip(&app.undo[n-2].panels[0].frames).filter(|(a,b)|Arc::ptr_eq(a,b)).count();
    assert_eq!(shared,96);
    assert!(app.undo[n-1].open()==app.project);
    // Looking up drawings already calculated.
    let cam=app.panel().camera;
    let see=|app:&App|{for f in app.panel().frames.iter().take(12){obj3d::strokes(&f.drawing.objects,&cam);}};
    see(&app);
    let clock=std::time::Instant::now();
    see(&app);
    println!("12 thumbnails: {:.2} ms",clock.elapsed().as_secs_f32()*1000.);
}

/// Files made before models had an identity still open, with one identity per model.
#[test]
fn older_projects_are_recognised(){
    let mut rex=painted_rex();rex.uid=0;
    let mut p=Project::empty();
    p.panels[0].sketch.objects=vec![rex.clone()];
    p.panels[0].frames=vec![Frame::new(Drawing{strokes:vec![],objects:vec![rex.clone()]}),Frame::new(Drawing{strokes:vec![],objects:vec![rex]})];
    let mut old:serde_json::Value=serde_json::to_value(&p).unwrap();
    for f in old["panels"][0]["frames"].as_array_mut().unwrap(){f["drawing"]["objects"][0].as_object_mut().unwrap().remove("uid");}
    let mut back:Project=serde_json::from_value(old).unwrap();
    crate::motion::unfold(&mut back).unwrap();
    crate::motion::identify(&mut back);
    let id=back.panels[0].sketch.objects[0].uid;
    assert!(id!=0&&back.panels[0].frames.iter().all(|f|f.drawing.objects[0].uid==id));
}

/// Playing the storyboard moves the models from case to case, image after image.
#[test]
fn storyboard_plays_as_a_movement(){
    let rex=painted_rex();
    let mut far=rex.clone();far.pos=[700.,300.];
    let mut app=app(vec![vec![rex.clone()],vec![far.clone()],vec![far]]);
    let n=app.panel().planned_images(app.project.fps) as usize;
    let seq=app.project.animatic_sequence();
    assert_eq!(seq.len(),3*n);
    let x=|p:&Project,i:usize|p.drawing_for(p.animatic_sequence()[i]).unwrap().objects[0].pos[0];
    for i in 1..=n{let d=x(&app.project,i)-x(&app.project,i-1);assert!(close(d,450./n as f32,0.5),"{i}: {d}");}
    // Nothing moves after the second case: it is simply held.
    assert!(seq[n..].iter().all(|s|s.way.is_none()));
    assert!(app.project.film_sequence()==seq);
    app.project.flow=false;
    assert!(app.project.animatic_sequence().iter().all(|s|s.way.is_none()));
}

/// A freehand figure painted at rest: same drawing, limbs included, as one hair turned.
#[test]
fn first_case_looks_like_the_next_ones(){
    let cam=obj3d::Camera::default();
    // A model of one's own can be looked at too: CROQUADE_MODELE=file.gltf
    let mut list=vec![("automate".to_string(),{
        let mut pad=SketchPad::blank();
        pad.start([crate::anatomy::lantern(),vec![]],1,false);pad.anatomy=crate::anatomy::lantern_bones();
        pad.try_brushes();pad.generate();
        pad.preview.unwrap()
    })];
    if let Some(p)=std::env::var_os("CROQUADE_MODELE"){
        let v:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        list.push(("perso".into(),serde_json::from_value(v["scenes"][0]["extras"]["croquade"]["personnage"].clone()).unwrap()));
    }
    let _=std::fs::create_dir_all("shots");
    for (name,mut o) in list{
        o.pos=[480.,270.];o.rot=[0.;3];o.joints.fill([0.;3]);o.size=58.;
        let size=|o:&Object3D|o.bounds(&cam).unwrap();
        let draw=|o:&Object3D|{
            let clock=std::time::Instant::now();
            let s=obj3d::strokes(std::slice::from_ref(o),&cam).to_vec();
            println!("{name}: {} strokes, {:.0} ms",s.len(),clock.elapsed().as_secs_f32()*1000.);
            export::render_image(&Drawing{strokes:s,objects:vec![]},&cam,1200)
        };
        let still=draw(&o);
        let mut t=o.clone();t.rot[0]=0.002;
        let turned=draw(&t);
        let (a,b)=(size(&o),size(&t));
        for k in 0..4{assert!((a[k]-b[k]).abs()<1.,"{name} {a:?} {b:?}");}
        let changed=still.pixels().zip(turned.pixels()).filter(|(a,b)|(0..3).any(|k|a.0[k].abs_diff(b.0[k])>90)).count();
        println!("{name}: {changed} pixels differ");
        assert!(changed<1500,"{name} {changed}");
        o.joints.fill([0.;3]);
        t.rot[0]=-0.6;t.set_joint(5,[0.,0.,0.5]);
        let bent=draw(&t);
        let mut sheet=image::RgbaImage::new(1200,675);
        for (i,im) in [still,bent].iter().enumerate(){
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(im,300,0,600,675).to_image(),i as i64*600,0);
        }
        sheet.save(format!("shots/premiere-case-{name}.png")).unwrap();
    }
}

/// Image by image works like the storyboard, and one case is one image.
#[test]
fn one_case_is_one_image(){
    let rex=painted_rex();
    let mut app=app(vec![vec![rex.clone()]]);
    app.mode=Mode::Animation;app.tool=Tool::Object;
    let ctx=egui::Context::default();
    let mut time=0.;
    let mut play=|app:&mut App,events:Vec<egui::Event>|{
        time+=0.05;
        let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(960.,540.))),time:Some(time),events,..Default::default()};
        let mut out=ctx.run_ui(input,|ui|{
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui,|ui|app.canvas(ui,Vec2::new(960.,540.)));
        });
        out.textures_delta.clear();
    };
    let mut drag=|app:&mut App,a:Pos2,d:Vec2|{
        let press=|pos:Pos2,pressed:bool|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
        play(app,vec![]);
        play(app,vec![egui::Event::PointerMoved(a)]);
        play(app,vec![press(a,true)]);
        for k in 1..=5{play(app,vec![egui::Event::PointerMoved(a+d*k as f32/5.)]);}
        play(app,vec![press(a+d,false)]);
        play(app,vec![]);
    };
    let cam=app.panel().camera;
    let body=|o:&Object3D|{let b=o.bounds(&cam).unwrap();Pos2::new(b[0]+(b[2]-b[0])*0.3,b[1]+8.)};
    // Beside the model nothing is created; on it, the first image is, and the model follows the pointer.
    drag(&mut app,Pos2::new(900.,40.),Vec2::new(10.,10.));
    assert!(app.panel().frames.is_empty());
    drag(&mut app,body(&rex),Vec2::new(60.,0.));
    assert_eq!(app.panel().frames.len(),1);
    let x=|app:&App,i:usize|app.panel().frames[i].drawing.objects[0].pos[0];
    assert!(close(x(&app,0),310.,3.),"{}",x(&app,0));
    assert_eq!(app.panel().sketch.objects[0].pos,rex.pos);
    // Each new image has the painted model where it was, ready to be moved.
    for i in 1..4{
        app.add_frame(false);
        assert_eq!((app.panel().frames.len(),app.sel_frame),(i+1,i));
        assert_eq!(x(&app,i),x(&app,i-1));
        assert!(app.panel().frames[i].drawing.objects[0].paint==rex.paint);
        app.select_obj(0);
        let at=body(&app.panel().frames[i].drawing.objects[0]);
        drag(&mut app,at,Vec2::new(60.,0.));
        assert!(close(x(&app,i)-x(&app,i-1),60.,3.));
    }
    // One image each, nothing added in between.
    let seq=app.project.scene_sequence(0);
    assert_eq!(seq.iter().map(|s|s.frame).collect::<Vec<_>>(),(0..4).map(Some).collect::<Vec<_>>());
    assert!(app.project.film_sequence()==seq);
    // A model taken away can be brought back from the image before, or the storyboard.
    app.target_mut().unwrap().objects.clear();
    let prev=app.models_before();app.take_models(&prev);
    assert_eq!(x(&app,3),x(&app,2));
    app.sel_frame=0;
    let prev=app.models_before();app.take_models(&prev);
    assert_eq!(x(&app,0),rex.pos[0]);
    // Without the option, a new image starts empty.
    app.keep_objects=false;app.add_frame(false);
    assert!(app.panel().frames[1].drawing.objects.is_empty());
}

/// The whole window, used with a real pointer: buttons are found by what is written on them.
pub(super) struct Screen{pub(super) size:Vec2,pub(super) ctx:egui::Context,time:f64,pub(super) texts:Vec<(String,Rect)>,pub(super) shapes:Vec<(Rect,egui::Shape)>}
impl Screen{
    pub(super) fn new(app:&mut App)->Self{
        let mut s=Self{size:Vec2::new(1500.,3600.),ctx:egui::Context::default(),time:0.,texts:vec![],shapes:vec![]};
        for _ in 0..3{s.play(app,vec![]);}
        s
    }
    pub(super) fn play(&mut self,app:&mut App,events:Vec<egui::Event>){
        self.time+=0.05;
        let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,self.size)),time:Some(self.time),events,..Default::default()};
        let mut frame=eframe::Frame::_new_kittest();
        let mut out=self.ctx.run_ui(input,|ui|eframe::App::ui(app,ui,&mut frame));
        out.textures_delta.clear();
        fn read(s:&egui::Shape,list:&mut Vec<(String,Rect)>){
            match s{
                egui::Shape::Text(t)=>list.push((t.galley.text().to_string(),t.visual_bounding_rect())),
                egui::Shape::Vec(v)=>v.iter().for_each(|s|read(s,list)),
                _=>{}
            }
        }
        self.texts.clear();
        for s in &out.shapes{read(&s.shape,&mut self.texts);}
        self.shapes=out.shapes.into_iter().map(|s|(s.clip_rect,s.shape)).collect();
    }
    pub(super) fn drag(&mut self,app:&mut App,a:Pos2,d:Vec2){
        let press=|pos:Pos2,pressed:bool|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
        self.play(app,vec![egui::Event::PointerMoved(a)]);
        self.play(app,vec![press(a,true)]);
        if d!=Vec2::ZERO{for k in 1..=5{self.play(app,vec![egui::Event::PointerMoved(a+d*k as f32/5.)]);}}
        self.play(app,vec![press(a+d,false)]);
        for _ in 0..2{self.play(app,vec![]);}
    }
    /// Clicks the last button with these words: the panel of the case comes after the model's.
    pub(super) fn click(&mut self,app:&mut App,label:&str){
        let at=self.texts.iter().rev().find(|t|t.0==label).unwrap_or_else(||panic!("no « {label} »")).1.center();
        self.drag(app,at,Vec2::ZERO);
    }
    /// The body of the first model, where it is drawn on the sheet.
    pub(super) fn body(&self,app:&App)->Pos2{
        let b=app.target().unwrap().objects[0].bounds(&app.panel().camera).unwrap();
        let r=app.content_rect(app.last_view);
        r.min+Vec2::new(b[0]+(b[2]-b[0])*0.3,b[1]+8.)*(r.width()/CANVAS_W)
    }
}

/// Removing the last case, or the last image, leaves a working window.
#[test]
fn removing_the_last_one_keeps_the_app_open(){
    let rex=painted_rex();
    for playing in [false,true]{
        let mut app=app(vec![vec![rex.clone()];3]);
        let mut s=Screen::new(&mut app);
        app.sel_panel=2;s.play(&mut app,vec![]);
        for left in [2,1,1]{
            if playing{app.start_play(&s.ctx,PlayKind::Animatic);for _ in 0..2{s.play(&mut app,vec![]);}assert!(app.playing.is_some());}
            s.click(&mut app,"🗑 Supprimer");
            assert_eq!(app.project.panels.len(),left);
        }
    }
}
#[test]
fn removing_the_last_image_keeps_the_app_open(){
    let rex=painted_rex();
    for playing in [false,true]{
        let mut app=app(vec![vec![rex.clone()]]);
        app.mode=Mode::Animation;
        for _ in 0..3{app.add_frame(false);}
        let mut s=Screen::new(&mut app);
        for left in [2,1,0]{
            if playing{app.start_play(&s.ctx,PlayKind::Scene);s.play(&mut app,vec![]);assert!(app.playing.is_some());}
            s.click(&mut app,"🗑 Supprimer");
            assert_eq!(app.panel().frames.len(),left);
        }
    }
}

/// Going image by image, or adding a case, the model can be moved at once: no tool to choose.
#[test]
fn models_are_ready_in_every_case(){
    let rex=painted_rex();
    let mut app=app(vec![vec![rex.clone()]]);
    let mut s=Screen::new(&mut app);
    let ready=|app:&App|app.tool==Tool::Object&&app.sel_obj_index()==Some(0);
    assert!(ready(&app));
    // Showing the model's settings changes nothing.
    assert!(app.undo.is_empty()&&!app.dirty);
    let move_it=|s:&mut Screen,app:&mut App|{
        let x=app.target().unwrap().objects[0].pos[0];
        let at=s.body(app);s.drag(app,at,Vec2::new(50.,0.));
        let y=app.target().unwrap().objects[0].pos[0];
        assert!(y>x+20.,"{x} {y}");
    };
    // Storyboard: the pencil was in use, a new case still gives a model to move.
    app.tool=Tool::Pen;s.play(&mut app,vec![]);
    s.click(&mut app,"✚ Case après");
    assert_eq!(app.project.panels.len(),2);assert!(ready(&app));
    move_it(&mut s,&mut app);
    assert_eq!(app.project.panels[0].sketch.objects[0].pos,rex.pos);
    // Image by image: looking creates nothing, moving creates the first image.
    app.tool=Tool::Pen;s.play(&mut app,vec![]);
    let before=app.project.panels[1].sketch.objects[0].pos;
    s.click(&mut app,"② Animation image par image");
    assert!(ready(&app)&&app.panel().frames.is_empty());
    move_it(&mut s,&mut app);
    assert_eq!(app.panel().frames.len(),1);
    assert_eq!(app.panel().sketch.objects[0].pos,before);
    assert!(app.panel().sketch.strokes.is_empty()&&app.panel().frames[0].drawing.strokes.is_empty());
    // Every new image after that, even coming from the pencil.
    for n in 2..5{
        app.tool=Tool::Pen;s.play(&mut app,vec![]);
        s.click(&mut app,"✚ Nouvelle image");
        assert_eq!(app.panel().frames.len(),n);assert!(ready(&app));
        move_it(&mut s,&mut app);
    }
    // Undoing goes back to a scene without images, still usable.
    let steps=app.undo.len();
    for k in (0..steps).rev(){app.do_undo();s.play(&mut app,vec![]);assert_eq!(app.undo.len(),k);}
    assert_eq!(app.project.panels.len(),1);
    for k in 1..=steps{app.do_redo();s.play(&mut app,vec![]);assert_eq!(app.undo.len(),k);}
    app.select_panel(1);
    assert_eq!(app.panel().frames.len(),4);
    // Someone drawing by hand keeps the pencil from one image to the next.
    app.tool=Tool::Pen;s.play(&mut app,vec![]);
    let r=app.last_view;s.drag(&mut app,r.min+Vec2::new(30.,30.),Vec2::new(80.,0.));
    assert_eq!(app.target().unwrap().strokes.len(),1);
    app.add_frame(false);
    assert!(app.tool==Tool::Pen);
}
