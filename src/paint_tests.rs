// Checks of the painting tools of the workshop.
use super::*;

/// Painting with a real pointer: on the drawing, on the volume, across shapes and undo.
#[test]
fn workshop_brushes_answer_the_mouse(){
    use crate::paint::{ERASE,FILL};
    let ctx=egui::Context::default();
    let mut pad=SketchPad::blank();
    let t=obj3d::find("trex").unwrap();
    pad.open(&Object3D::new(t,[480.,270.],[0,0,0,255]),None);
    pad.tool=PAINT;
    let screen=Rect::from_min_size(Pos2::ZERO,Vec2::new(1000.,820.));
    let mut time=0.;
    let mut play=|pad:&mut SketchPad,events:Vec<egui::Event>|{
        time+=0.05;
        let input=egui::RawInput{screen_rect:Some(screen),time:Some(time),events,..Default::default()};
        let mut area=Rect::NOTHING;
        let mut out=ctx.run_ui(input,|ui|{
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui,|ui|{area=ui.max_rect();if pad.tab==2{pad.show_volume(ui);}else{pad.draw(ui);}});
        });
        out.textures_delta.clear();
        area
    };
    let area=play(&mut pad,vec![]);
    let s=(area.height()-20.)/320.;
    let screen_of=|p:[f32;2]|area.center()-Vec2::new(150.,160.)*s+Vec2::new(p[0],p[1])*s;
    let mut drag=|pad:&mut SketchPad,button:egui::PointerButton,a:Pos2,d:Vec2|{
        let press=|pos:Pos2,pressed:bool|egui::Event::PointerButton{pos,button,pressed,modifiers:Default::default()};
        play(pad,vec![egui::Event::PointerMoved(a)]);
        play(pad,vec![press(a,true)]);
        for k in 1..=5{if d!=Vec2::ZERO{play(pad,vec![egui::Event::PointerMoved(a+d*k as f32/5.)]);}}
        play(pad,vec![press(a+d,false)]);
        play(pad,vec![]);
    };
    let left=egui::PointerButton::Primary;
    let link=pad.link.clone().unwrap();
    let thigh=link.pieces.iter().position(|p|p.bone==t.bone_index("Jambe proche : cuisse").unwrap()).unwrap();
    let b=crate::solid::bbox(&pad.views[0][link.pieces[thigh].lines[0].unwrap()]);
    let c=[(b[0]+b[2])*0.5,(b[1]+b[3])*0.5];
    // A stroke on the thigh lies where the pointer went, on both legs.
    let steps=pad.undo.len();
    drag(&mut pad,left,screen_of([c[0]-4.,c[1]]),Vec2::new(8.*s,0.));
    assert_eq!(pad.paint.strokes.len(),2);
    assert_eq!(pad.undo.len(),steps+1);
    let (one,two)=(&pad.paint.strokes[0],&pad.paint.strokes[1]);
    assert_eq!(one.pts[0].piece as usize,thigh);
    assert_eq!(two.pts[0].piece as usize,link.pieces[thigh].twin.unwrap());
    assert!((one.pts[0].p[2]+two.pts[0].p[2]).abs()<1e-3&&one.pts[0].p[2]<0.);
    for (d,x) in [(one.pts[0],-4.),(*one.pts.last().unwrap(),4.)]{
        let q=link.sheet(0,[d.p[0],d.p[1]]);
        assert!((q[0]-c[0]-x).abs()<1.5&&(q[1]-c[1]).abs()<0.5,"{q:?} {c:?}");
    }
    // Moving the thigh afterwards takes its colour along.
    let first=pad.paint.strokes[0].pts[0].p;
    let start=pad.draft();
    pad.grab=Some(Grab{line:link.pieces[thigh].lines[0].unwrap(),handle:[0,0],push:false,from:[0.,0.],frame:[0.;4],start});
    pad.drag_to([5.,0.]);
    pad.drag_to([10.,0.]);
    pad.grab=None;
    assert!((pad.paint.strokes[0].pts[0].p[0]-first[0]-10./link.scale).abs()<0.01);
    pad.undo_step(false);
    assert!(pad.paint.is_empty());
    pad.undo_step(true);
    assert_eq!(pad.paint.strokes.len(),2);
    // The bucket colours the leg and no more; taking the colour back empties it.
    pad.pen=FILL;pad.tint=[200,30,40,255];
    let middle=screen_of([(link.sheet(0,[pad.paint.strokes[0].pts[0].p[0],0.])[0]),c[1]]);
    drag(&mut pad,left,middle,Vec2::ZERO);
    let n=pad.paint.fills.len();
    assert!(n>=2&&n<link.pieces.len(),"{n}");
    assert!(pad.paint.fills.iter().all(|f|link.pieces[f.piece as usize].twin.is_some()));
    pad.empty=true;
    drag(&mut pad,left,middle,Vec2::ZERO);
    assert!(pad.paint.fills.is_empty());
    // In the volume the left button paints and the right one turns.
    pad.generate();
    pad.pen=1;
    let (angle,n)=(pad.angle,pad.paint.strokes.len());
    drag(&mut pad,egui::PointerButton::Secondary,area.center(),Vec2::new(60.,0.));
    assert!((pad.angle-angle).abs()>0.3&&pad.paint.strokes.len()==n);
    let angle=pad.angle;
    drag(&mut pad,left,area.center()-Vec2::new(40.,0.),Vec2::new(80.,10.));
    assert!(pad.angle==angle&&pad.paint.strokes.len()>n);
    assert!(pad.preview.as_ref().unwrap().paint==pad.paint);
    // The eraser takes away what it touches.
    let points=|p:&SketchPad|p.paint.strokes.iter().map(|s|s.pts.len()).sum::<usize>();
    let before=points(&pad);
    pad.pen=ERASE;
    drag(&mut pad,left,area.center()-Vec2::new(40.,0.),Vec2::new(4.,0.));
    assert!(points(&pad)<before);
    // Without a paint tool the left button turns again.
    pad.tool=MODIFY;
    drag(&mut pad,left,area.center(),Vec2::new(30.,0.));
    assert!(pad.angle!=angle);
    // Saved with the model, the colours come back.
    let o=pad.preview.clone().unwrap();
    let baked=crate::library::bake(&o,"peint","Peint").unwrap();
    assert!(Object3D::new(&baked,o.pos,o.color).paint==o.paint);
    let mut again=SketchPad::blank();
    assert!(again.open(&o,None)&&again.paint==o.paint);
}

/// Every brush on several kinds of models, at rest, turned and bent.
#[test]
fn painted_models_keep_their_colours(){
    let cam=obj3d::Camera::default();
    let mut sheet=image::RgbaImage::new(1920,5*400);
    let mut slowest=0.;
    for (row,id) in ["trex","studio_adulte","chouette","robot","automate"].into_iter().enumerate(){
        let mut pad=SketchPad::blank();
        match id{
            "chouette"=>pad.start(crate::sketch::owl(),3,false),
            "robot"=>pad.start([crate::ink::robot(),vec![]],0,false),
            "automate"=>{pad.start([crate::anatomy::lantern(),vec![]],1,false);pad.anatomy=crate::anatomy::lantern_bones();}
            _=>{pad.open(&Object3D::new(obj3d::find(id).unwrap(),[480.,270.],[40,43,56,255]),None);}
        }
        pad.try_brushes();
        assert!(!pad.paint.strokes.is_empty()&&!pad.paint.fills.is_empty(),"{id}");
        pad.generate();
        let mut o=pad.preview.clone().unwrap();
        let saved:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert!(saved.paint==o.paint);
        let high=o.ink.iter().flatten().fold([f32::MAX,f32::MIN],|b,p|[b[0].min(p[1]).min(p[0]*0.7),b[1].max(p[1]).max(p[0]*0.7)]);
        o.pos=[480.,270.];o.size=360./(high[1]-high[0]);
        for (k,(angle,bend)) in [(0.,0.),(-0.7,0.),(0.6,0.7),(3.1,0.)].into_iter().enumerate(){
            o.rot=[angle,0.05*k as f32,0.];
            o.joints.fill([0.;3]);
            if bend!=0.{for b in [2,5,11]{o.set_joint(b,[0.,0.,bend]);}}
            let clock=std::time::Instant::now();
            let strokes=obj3d::strokes(std::slice::from_ref(&o),&cam).to_vec();
            let time=clock.elapsed().as_secs_f32();
            if k>0{slowest=f32::max(slowest,time);}
            println!("{id} {k}: {} strokes, {:.0} ms",strokes.len(),time*1000.);
            assert!(strokes.iter().flat_map(|s|&s.pts).all(|p|p[0].is_finite()&&p[1].is_finite()));
            assert!(k==3||!crate::paint::render(&o,&cam).is_empty(),"{id} {k}");
            let d=Drawing{strokes,objects:vec![]};
            if k<2&&(row==0||row==3){
                // A closer look at two of them.
                let big=export::render_image(&d,&cam,1920);
                let _=std::fs::create_dir_all("shots");
                image::imageops::crop_imm(&big,480,140,960,800).to_image().save(format!("shots/peinture-{id}-{k}.png")).unwrap();
            }
            let tile=export::render_image(&d,&cam,960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,240,70,480,400).to_image(),k as i64*480,row as i64*400);
        }
    }
    let _=std::fs::create_dir_all("shots");
    sheet.save("shots/peinture.png").unwrap();
    println!("slowest: {:.0} ms",slowest*1000.);
}
