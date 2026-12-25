// Checks of the effects: fog, sliding backdrops, scenes coming out of a colour or going into it.
use super::motion_tests::{app,close,painted_rex,Screen};
use super::*;
use crate::haze::{Dissolve,Fog};
use crate::stage::{self,Axis,Plane};
use obj3d::Camera;

const RED:[u8;4]=[200,30,30,255];
fn wall(at:f32)->Plane{let mut p=Plane::new(Axis::X,&[]);p.at=at;p.fill=Some(RED);p}
fn band(p:&mut Plane,x:[f32;2],y:f32,width:f32,color:[u8;4]){p.strokes.push(Stroke{pts:vec![[x[0],y],[x[1],y]],color,width});}
fn shot(app:&App,decor:&[Plane],w:u32)->image::RgbaImage{let p=app.panel();export::render_scene(&p.sketch,&p.camera,decor,w)}
fn px(im:&image::RgbaImage,x:u32,y:u32)->[u8;4]{im.get_pixel(x,y).0}

#[test]
fn far_things_melt_into_the_fog(){
    let mut app=app(vec![vec![]]);
    let clear=shot(&app,&[wall(300.)],960);
    app.project.panels[0].camera.fog=Some(Fog::default());
    let fog=Fog::default().color;
    // The farther, the closer to the colour of the fog.
    let gap=|at:f32|{let c=px(&shot(&app,&[wall(at)],960),480,420);(0..3).map(|k|(c[k] as i32-fog[k] as i32).abs()).sum::<i32>()};
    let list=[0.,300.,700.,1200.,1500.,2000.].map(gap);
    assert!(list.windows(2).all(|w|w[0]>=w[1])&&list[0]>300&&list[3]<list[1]/2&&list[4]==list[5]&&list[5]<50,"{list:?}");
    assert_eq!(px(&shot(&app,&[wall(0.)],960),480,200),px(&clear,480,200));
    // A backdrop kept out of it stays as painted.
    let mut out=wall(1200.);out.clear=true;
    assert_eq!(px(&shot(&app,&[out],960),480,200)[..3],RED[..3]);
    // Moving the camera back doesn't thicken it.
    let before=px(&shot(&app,&[wall(600.)],960),480,250);
    app.project.panels[0].camera.shift[2]=250.;
    let after=px(&shot(&app,&[wall(600.)],960),480,250);
    assert!((0..3).all(|k|before[k].abs_diff(after[k])<3),"{before:?} {after:?}");
    app.project.panels[0].camera.shift[2]=0.;
    // Models too, unless told otherwise; the near ones are untouched.
    let mut o=painted_rex();o.grounded=true;
    let dark=|cam:&Camera,depth:f32|{let mut o=o.clone();o.depth=depth;stage::scene(&[o],&[],&Camera{ground_line:false,..*cam},&[]).layers.last().unwrap().strokes.iter().map(|s|s.color[..3].iter().map(|c|*c as u32).sum::<u32>()).min().unwrap()};
    let cam=app.panel().camera;
    let none=Camera{fog:None,..cam};
    let plain=Camera{fog:Some(Fog{models:false,..Fog::default()}),..cam};
    assert!(dark(&cam,-900.)>dark(&none,-900.)+150,"{} {}",dark(&cam,-900.),dark(&none,-900.));
    assert_eq!(dark(&plain,-900.),dark(&none,-900.));
    assert_eq!(dark(&cam,200.),dark(&none,200.));
}

/// Seen at an angle, the fog thickens along a backdrop, without a seam or a jump.
#[test]
fn the_fog_is_smooth_along_a_backdrop(){
    let mut app=app(vec![vec![]]);
    let c=&mut app.project.panels[0].camera;
    c.fog=Some(Fog{from:-400.,to:900.,..Fog::default()});c.yaw=0.9;c.ground_line=false;
    for w in [960,1920,700]{
        let im=shot(&app,&[wall(200.)],w);
        let y=w*540/960/3;
        // Inside the backdrop: beyond its edge there is only fog.
        let green:Vec<i32>=(w*3/10..w*9/10).map(|x|px(&im,x,y)[1] as i32).collect();
        let (a,b)=(green[0],green[green.len()-1]);
        assert!((a-b).abs()>40,"{a} {b}");
        assert!(green.windows(2).all(|g|(g[0]-g[1]).abs()<=7&&(g[1]-g[0])*(b-a)>=0),"{w} {green:?}");
        // Nor from one row to the next.
        let col:Vec<i32>=(y-20..y+20).map(|y|px(&im,w/2,y)[1] as i32).collect();
        assert!(col.windows(2).all(|g|(g[0]-g[1]).abs()<=5),"{w} {col:?}");
    }
}

/// Crossed strokes of the same colour make a single layer in the fog.
#[test]
fn paint_in_the_fog_is_one_layer(){
    let mut app=app(vec![vec![]]);
    let c=&mut app.project.panels[0].camera;
    c.fog=Some(Fog{from:-400.,to:900.,..Fog::default()});c.yaw=0.9;
    let mut p=wall(200.);p.fill=None;
    band(&mut p,[-300.,1200.],200.,300.,RED);
    let one=shot(&app,&[p.clone()],960);
    band(&mut p,[-300.,1200.],210.,200.,RED);
    let two=shot(&app,&[p],960);
    assert!(one==two&&one.pixels().any(|p|p.0[0]>p.0[1].saturating_add(30)));
}

#[test]
fn a_backdrop_slides_and_goes_on_in_the_next_case(){
    let mut app=app(vec![vec![],vec![]]);
    let mut p=wall(0.);
    p.fill=None;p.scroll=[120.,0.];p.mirror=false;
    p.strokes=vec![Stroke{pts:vec![[300.,200.]],color:RED,width:60.}];
    app.project.fps=12;
    for q in &mut app.project.panels{q.decor=vec![p.clone()];q.duration=1.;}
    let seq=app.project.animatic_sequence();
    assert_eq!(seq.len(),24);
    // The middle of the spot, at every image of the film.
    let place=|app:&App,s:crate::model::Shot|{
        let im=shot(app,&app.project.decor_for(s),960);
        let on:Vec<u32>=(0..960).filter(|x|px(&im,*x,200)[1]<100).collect();
        on.iter().sum::<u32>() as f32/on.len().max(1) as f32
    };
    for (k,s) in seq.iter().enumerate(){let x=place(&app,*s);assert!(close(x,300.+k as f32*10.,1.5),"{k} {x}");}
    assert!(seq.windows(2).all(|w|w[0]!=w[1]),"no image is skipped");
    // At rest, a case shows its first image.
    assert!(app.project.decor_at(1,None)[0].now.shift[0]==120.);
    // Gone on one side, it comes back on the other.
    let look=|shift:f32,mirror:bool|{let mut q=p.clone();q.mirror=mirror;q.now.shift=[shift,0.];shot(&app,&[q],960)};
    let whole=look(0.,false);
    let [a,b]=p.span(stage::GROUND)[0];
    let full=b-a;
    assert!(full>900.,"{full}");
    assert!(look(full,false)==whole&&look(-full,false)==whole);
    // Turned over, it takes two turns.
    assert!(look(full,true)!=whole&&look(2.*full,true)==whole&&look(-2.*full,true)==whole);
    // Without scrolling, the images stay the same one (nothing to draw again).
    for q in &mut app.project.panels{q.decor[0].scroll=[0.;2];}
    let seq=app.project.animatic_sequence();
    assert!(seq[..12].iter().all(|s|*s==seq[0]&&s.tick.is_none()));
}

/// Turned over, both sides of the joint are the same colour.
#[test]
fn the_joint_does_not_show(){
    let app=app(vec![vec![]]);
    let mut p=wall(0.);
    let [a,b]=p.span(stage::GROUND)[0];
    for i in 0..40{let x=a+(b-a)*i as f32/40.;let c=(i*6) as u8;band(&mut p,[x,x+(b-a)/40.],200.,200.,[c,c,c,255]);}
    p.fill=None;
    let jump=|mirror:bool|{
        let mut q=p.clone();q.mirror=mirror;q.now.shift=[480.-a,0.];
        let im=shot(&app,&[q],960);
        (100..860u32).map(|x|px(&im,x,200)[0].abs_diff(px(&im,x+8,200)[0])).max().unwrap()
    };
    assert!(jump(false)>150&&jump(true)<20,"{} {}",jump(false),jump(true));
}

/// The whole picture, models and pencil included, comes out of a colour and goes into another.
#[test]
fn the_scene_fades(){
    let mut app=app(vec![vec![painted_rex()],vec![]]);
    app.project.fps=12;app.project.flow=false;
    app.project.panels[1].duration=1.;
    let p=&mut app.project.panels[0];
    p.duration=2.;p.decor=vec![wall(300.)];
    p.sketch.strokes.push(Stroke{pts:vec![[100.,100.],[800.,100.]],color:[0,0,0,255],width:20.});
    p.fades=[Some(Dissolve{color:[10,20,30],secs:0.5}),Some(Dissolve{color:[250,240,0],secs:0.25})];
    let seq=app.project.animatic_sequence();
    let im:Vec<_>=seq.iter().map(|s|export::render_shot(&app.project,*s,480)).collect();
    let clear={let p=app.panel();export::render_scene(&p.sketch,&p.camera,&p.decor,480)};
    let all=|im:&image::RgbaImage,c:[u8;4]|im.pixels().all(|p|p.0==c);
    assert_eq!(seq.len(),36);
    assert!(all(&im[0],[10,20,30,255])&&all(&im[23],[250,240,0,255]));
    // 6 images to appear, 3 to disappear; nothing in between, nor in the next case.
    for k in 0..36{assert_eq!(seq[k].tick.is_some(),k<6||(21..24).contains(&k),"{k}");}
    assert!(im[6]==clear&&im[20]==clear&&im[1]!=clear&&im[21]!=clear);
    assert!(all(&im[25],px(&im[24],5,5))||im[24]==im[35]);
    // Little by little, everywhere: on the wall, on the pencil line.
    for (x,y) in [(240,30),(240,50)]{
        let v:Vec<i32>=im[..7].iter().map(|i|px(i,x,y)[0] as i32).collect();
        let (a,b)=(v[0],v[6]);
        for (k,c) in v.iter().enumerate(){assert!((*c as f32-(a as f32+(b-a) as f32*k as f32/6.)).abs()<2.,"{v:?}");}
    }
    // Longer than the case: it takes all of it, and still ends clear.
    app.project.panels[0].fades=[Some(Dissolve{color:[0;3],secs:9.}),None];
    let seq=app.project.animatic_sequence();
    assert!(seq[..23].iter().all(|s|app.project.veil_for(*s).is_some())&&app.project.veil_for(seq[23]).is_none());
    // A case of one image stays visible.
    app.project.panels[0].duration=0.05;
    assert!(app.project.animatic_sequence()[0].tick.is_none());
    // Image by image: held images count for their length, in the scene and in the film.
    app.project.panels[0].fades=[None,Some(Dissolve{color:[0;3],secs:0.25})];
    app.mode=Mode::Animation;
    for _ in 0..3{app.add_frame(false);}
    app.project.panels[0].frames[2].hold=4;
    for seq in [app.project.scene_sequence(0),app.project.film_sequence()]{
        let on:Vec<usize>=(0..seq.len()).filter(|k|seq[*k].tick.is_some()).collect();
        assert_eq!(on,[3,4,5]);
        assert_eq!(app.project.veil_for(seq[5]).unwrap().color,[0,0,0,255]);
    }
    // The next case doesn't take the fade with the set.
    app.add_panel();
    assert_eq!(app.panel().fades,[None;2]);
}

/// Seen while playing, in both steps, and saved with the project.
#[test]
fn the_effects_are_played_and_kept(){
    let mut app=app(vec![vec![painted_rex()]]);
    let mut p=wall(500.);
    band(&mut p,[100.,300.],200.,60.,[20,60,200,255]);
    p.scroll=[240.,0.];p.clear=true;p.mirror=false;
    app.project.panels[0].decor=vec![p];app.project.panels[0].camera.fog=Some(Fog{color:[1,2,3],..Fog::default()});
    app.project.panels[0].fades=[None,Some(Dissolve{color:[9,8,7],secs:0.3})];
    app.project.fps=20;app.project.panels[0].duration=0.5;
    let text=serde_json::to_string(&crate::motion::fold(&app.project)).unwrap();
    let mut back:Project=serde_json::from_str(&text).unwrap();
    crate::motion::unfold(&mut back).unwrap();
    assert!(back.panels==app.project.panels);
    assert!(crate::motion::Snapshot::take(&app.project,None).open().panels==app.project.panels);
    // A backdrop without effects is written as before.
    let old=serde_json::to_string(&wall(1.)).unwrap();
    assert!(!serde_json::to_string(&Panel::new(1)).unwrap().contains("fades"));
    // Settings that no longer exist are read without harm.
    let was=old.replacen('{',r#"{"front":true,"opacity":[0.5,1.0],"fade":{"way":"V0","from":0.1,"to":0.5},"#,1);
    assert!(serde_json::from_str::<Plane>(&was).unwrap()==serde_json::from_str::<Plane>(&old).unwrap());
    assert!(!["fade","front","opacity","scroll","clear","mirror","now"].iter().any(|w|old.contains(w)),"{old}");
    assert!(!serde_json::to_string(&Camera::stage()).unwrap().contains("fog"));
    for mode in [Mode::Storyboard,Mode::Animation]{
        app.playing=None;app.mode=mode;
        if mode==Mode::Animation{for _ in 0..4{app.add_frame(false);}}
        let mut s=Screen::new(&mut app);
        s.click(&mut app,"▶ Lecture");
        let mut seen=std::collections::BTreeMap::new();
        let mut veiled=0;
        for _ in 0..24{
            s.play(&mut app,vec![]);
            let r=app.last_view.expand(1.);
            let sheet:String=s.shapes.iter().filter(|(c,x)|r.contains_rect(*c)&&!matches!(x,egui::Shape::Text(_))).map(|(_,x)|format!("{x:?}")).collect();
            let pb=app.playing.as_ref().unwrap();
            // The colour is laid over everything.
            if let Some(v)=app.project.veil_for(pb.seq[pb.idx]){
                let c=tint_color(v.color,None,1.);
                let last=s.shapes.iter().rev().find(|(c,x)|r.contains_rect(*c)&&matches!(x,egui::Shape::Mesh(_)));
                assert!(matches!(last,Some((_,egui::Shape::Mesh(m))) if m.vertices.iter().all(|v|v.color==c)));
                veiled+=1;
            }
            seen.insert(pb.idx,sheet);
        }
        assert!(veiled>1,"{veiled}");
        let pictures:std::collections::HashSet<_>=seen.values().collect();
        assert!(seen.len()>=4&&pictures.len()==seen.len(),"{} {}",seen.len(),pictures.len());
    }
}

/// The panel, with a real pointer.
#[test]
fn the_effects_are_set_in_the_panel(){
    let mut app=app(vec![vec![]]);
    let mut s=Screen::new(&mut app);
    s.click(&mut app,"📷 Scène");
    s.click(&mut app,"✚ Fond X (de face)");
    let plane=|app:&App|app.panel().decor[0].clone();
    s.click(&mut app,"🌫 Brouillard d’éloignement");
    assert_eq!(app.panel().camera.fog,Some(Fog::default()));
    s.click(&mut app,"Dans le brouillard");
    assert!(plane(&app).clear);
    s.click(&mut app,"Défilement");for _ in 0..12{s.play(&mut app,vec![]);}
    // A slider is on the left of its name.
    let slide=|s:&mut Screen,app:&mut App,name:&str,d:f32|{
        let r=s.texts.iter().rev().find(|t|t.0==name).unwrap_or_else(||panic!("{name}")).1;
        s.drag(app,Pos2::new(r.min.x-115.,r.center().y),Vec2::new(d,0.));
    };
    slide(&mut s,&mut app,"Défile ↔",25.);
    let v=plane(&app).scroll;
    assert!(v[0]!=0.&&v[1]==0.,"{v:?}");
    s.click(&mut app,"Raccord en miroir");assert!(!plane(&app).mirror);
    s.click(&mut app,"Arrêter le défilement");assert_eq!(plane(&app).scroll,[0.;2]);
    app.do_undo();assert_eq!(plane(&app).scroll,v);
    // The fade of the scene: on at the start, then at the end, its length with the slider.
    for _ in 0..2{s.play(&mut app,vec![]);}
    s.click(&mut app,"Fondu au début");
    assert_eq!(app.panel().fades,[Some(Dissolve{color:[0;3],secs:1.}),None]);
    slide(&mut s,&mut app,"Durée du fondu",30.);
    let long=app.panel().fades[0].unwrap().secs;
    assert!(long!=1.&&(0.1..=2.).contains(&long),"{long}");
    s.click(&mut app,"Fondu à la fin");
    assert!(app.panel().fades.iter().all(|f|f.is_some()));
    app.do_undo();assert!(app.panel().fades[1].is_none());
    app.do_undo();assert_eq!(app.panel().fades[0].unwrap().secs,1.);
    app.do_undo();assert_eq!(app.panel().fades,[None;2]);
    assert!(!s.texts.iter().any(|t|["Avant-plan","Fondu"].contains(&t.0.as_str())));
    // Everything is undone, one thing after the other, down to the bare sheet.
    for _ in 0..12{app.do_undo();}
    assert!(app.panel().decor.is_empty()&&app.panel().camera.fog.is_none());
}

/// A full painted set in the fog is drawn quickly enough to be played.
#[test]
fn the_effects_stay_quick(){
    let mut cam=Camera::stage();
    cam.yaw=0.6;cam.pitch=0.3;cam.horizon=270.;cam.fog=Some(Fog::default());
    let mut p=wall(500.);
    for k in 0..150{
        let y=20.+(k*37%400) as f32;
        p.strokes.push(Stroke{pts:(0..60).map(|i|[i as f32*18.,y+20.*(i as f32*0.4+k as f32).sin()]).collect(),color:[(k*3) as u8,120,90,255],width:14.});
    }
    let t=std::time::Instant::now();
    let mut n=0;
    for k in 0..10{p.now.shift=[k as f32*7.+1.,0.];n=stage::scene(&[],&[],&cam,&[p.clone()]).layers.iter().map(|l|l.strokes.len()).sum::<usize>();}
    let each=t.elapsed().as_millis()/10;
    println!("{each} ms, {n} cells");
    assert!(each<150,"{each} ms, {n} cells");
}
