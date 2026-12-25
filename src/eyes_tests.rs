//! Looking closer by hand, with a real pointer.
use super::*;
use super::eyes::{Eye,PART,TALKING,VOLUME};
use egui::{Event,PointerButton::{self,Middle,Primary,Secondary}};

struct Desk{ctx:egui::Context,time:f64,area:Rect}
impl Desk{
    fn new(pad:&mut SketchPad)->Self{
        let mut d=Self{ctx:egui::Context::default(),time:0.,area:Rect::NOTHING};
        for _ in 0..2{d.play(pad,vec![]);}
        d
    }
    fn play(&mut self,pad:&mut SketchPad,events:Vec<Event>){
        self.time+=0.05;
        let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(1000.,820.))),time:Some(self.time),events,..Default::default()};
        let mut area=Rect::NOTHING;
        let mut out=self.ctx.run_ui(input,|ui|{
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui,|ui|{
                area=ui.max_rect();
                let which=if pad.tab==APART{PART}else if pad.tab==2{VOLUME}else{pad.tab};
                if pad.tab==MOUTH{return pad.draw_mouth_sheet(ui)}
                if pad.tab==APART{pad.draw_part(ui);}else if pad.tab==2{pad.show_volume(ui);}else{pad.draw(ui);}
                pad.eye_bar(ui,area,which);
            });
        });
        out.textures_delta.clear();
        self.area=area;
    }
    fn wheel(&mut self,pad:&mut SketchPad,at:Pos2,up:f32){
        self.play(pad,vec![Event::PointerMoved(at)]);
        self.play(pad,vec![Event::MouseWheel{unit:egui::MouseWheelUnit::Point,delta:Vec2::new(0.,up),phase:egui::TouchPhase::Move,source:egui::MouseWheelSource::Unknown,modifiers:Default::default()}]);
        for _ in 0..12{self.play(pad,vec![]);}
    }
    fn drag(&mut self,pad:&mut SketchPad,button:PointerButton,a:Pos2,d:Vec2){
        let press=|pos,pressed|Event::PointerButton{pos,button,pressed,modifiers:Default::default()};
        self.play(pad,vec![Event::PointerMoved(a)]);
        self.play(pad,vec![press(a,true)]);
        if d!=Vec2::ZERO{for k in 1..=6{self.play(pad,vec![Event::PointerMoved(a+d*k as f32/6.)]);}}
        self.play(pad,vec![press(a+d,false)]);
        self.play(pad,vec![]);
    }
    fn space(&mut self,pad:&mut SketchPad,pressed:bool){
        self.play(pad,vec![Event::Key{key:Key::Space,physical_key:None,pressed,repeat:false,modifiers:Default::default()}]);
    }
    /// A place of the page on the screen.
    fn at(&self,e:Eye,p:[f32;2])->Pos2{
        let r=self.area;
        let s=(r.height()-20.)/320.;
        let (o,s)=e.seen(r,(r.center()-Vec2::new(150.,160.)*s,s));
        o+Vec2::new(p[0],p[1])*s
    }
}
fn cat()->SketchPad{let mut p=SketchPad::blank();p.start_sheet(sheets().iter().position(|s|s.0=="Chat").unwrap());p}
fn near(a:[f32;2],b:[f32;2],d:f32){assert!(crate::solid::dist(a,b)<d,"{a:?} {b:?}");}

/// The wheel brings closer what is under the pointer, and drawing lands under it.
#[test]
fn a_page_zooms_under_the_pointer(){
    let mut pad=cat();
    let mut d=Desk::new(&mut pad);
    assert_eq!(pad.eyes.at[0],Eye::default());
    let spot=[210.,90.];
    let on=d.at(pad.eyes.at[0],spot);
    d.wheel(&mut pad,on,350.);
    let e=pad.eyes.at[0];
    assert!(e.zoom>2.5&&e.zoom<6.,"{e:?}");
    assert!(d.at(e,spot).distance(on)<0.1);
    // A stroke of the contour.
    pad.tool=0;
    let n=pad.views[0].len();
    let (a,b)=([200.,85.],[215.,95.]);
    let (p,q)=(d.at(e,a),d.at(e,b));
    d.drag(&mut pad,Primary,p,q-p);
    assert_eq!(pad.views[0].len(),n+1);
    let l=pad.views[0].last().unwrap();
    near(l[0],a,0.1);near(*l.last().unwrap(),b,0.1);
    // A joint of the skeleton.
    pad.tool=2;
    let k=(0..pad.anatomy.points.len()).min_by(|&i,&j|crate::solid::dist(pad.anatomy.points[i],spot).total_cmp(&crate::solid::dist(pad.anatomy.points[j],spot))).unwrap();
    let was=pad.anatomy.points[k];
    pad.eyes.at[0].shift+=d.area.center()-d.at(pad.eyes.at[0],was);
    let e=pad.eyes.at[0];
    let p=d.at(e,was);
    d.drag(&mut pad,Primary,p,d.at(e,[was[0]+8.,was[1]+5.])-p);
    near(pad.anatomy.points[k],[was[0]+8.,was[1]+5.],0.1);
    // A shape is taken, too.
    pad.tool=MODIFY;pad.picked=None;
    let p=d.at(e,pad.views[0][0][0]);
    pad.eyes.at[0].shift+=d.area.center()-p;
    d.drag(&mut pad,Primary,d.area.center(),Vec2::ZERO);
    assert!(pad.picked.is_some());
}

/// The other buttons and the space bar move the page, whatever the tool, and never draw.
#[test]
fn the_page_moves_without_drawing(){
    let mut pad=cat();
    let mut d=Desk::new(&mut pad);
    pad.eyes.at[0].zoom=4.;
    let c=d.area.center();
    for tool in [0,1,2,MODIFY,PUSH,PAINT,CUT,REF]{
        pad.tool=tool;
        for button in [Middle,Secondary]{
            pad.eyes.at[0].shift=Vec2::ZERO;
            let (views,steps,a,paint)=(pad.views.clone(),pad.undo.len(),pad.anatomy.clone(),pad.paint.clone());
            d.drag(&mut pad,button,c,Vec2::new(60.,-48.));
            let s=pad.eyes.at[0].shift;
            assert!(s.x>45.&&s.x<61.&&s.y< -35.&&s.y> -49.,"{tool} {s:?}");
            assert!(views==pad.views&&steps==pad.undo.len()&&a==pad.anatomy&&paint==pad.paint,"{tool}");
        }
        pad.eyes.at[0].shift=Vec2::ZERO;
        let (views,steps,paint)=(pad.views.clone(),pad.undo.len(),pad.paint.clone());
        d.space(&mut pad,true);
        d.drag(&mut pad,Primary,c,Vec2::new(60.,-48.));
        d.space(&mut pad,false);
        assert!(pad.eyes.at[0].shift.x>45.,"{tool}");
        assert!(views==pad.views&&steps==pad.undo.len()&&paint==pad.paint,"{tool}");
    }
    // The hand is put down: the next stroke draws again.
    pad.tool=0;
    let n=pad.views[0].len();
    d.drag(&mut pad,Primary,c,Vec2::new(30.,30.));
    assert_eq!(pad.views[0].len(),n+1);
    // The page never leaves the window.
    for _ in 0..40{d.drag(&mut pad,Middle,c,Vec2::new(300.,300.));}
    let e=pad.eyes.at[0];
    assert!(e.shift.x<=d.area.width()*2.+0.1&&e.shift.y<=d.area.height()*2.+0.1);
}

/// The buttons in the corner, without anything drawn behind them.
#[test]
fn the_corner_buttons_zoom_and_come_back(){
    let mut pad=cat();
    let mut d=Desk::new(&mut pad);
    pad.tool=0;
    let (n,steps)=(pad.views[0].len(),pad.undo.len());
    let c=d.area.right_bottom();
    let spots=[-191.,-95.,-48.].map(|x|c+Vec2::new(x,-26.));
    d.drag(&mut pad,Primary,spots[1],Vec2::ZERO);
    d.drag(&mut pad,Primary,spots[1],Vec2::ZERO);
    assert!((pad.eyes.at[0].zoom-1.5625).abs()<1e-3,"{:?}",pad.eyes.at[0]);
    d.drag(&mut pad,Primary,spots[0],Vec2::ZERO);
    assert!((pad.eyes.at[0].zoom-1.25).abs()<1e-3,"{:?}",pad.eyes.at[0]);
    d.drag(&mut pad,Primary,spots[2],Vec2::ZERO);
    assert_eq!(pad.eyes.at[0],Eye::default());
    // Not even when the hand slips.
    d.drag(&mut pad,Primary,spots[1],Vec2::new(-80.,-60.));
    d.drag(&mut pad,Primary,c+Vec2::new(-150.,-26.),Vec2::new(-20.,-60.));
    assert_eq!((pad.views[0].len(),pad.undo.len()),(n,steps));
    // Each view has its own look, and another model starts whole.
    pad.eyes.at[0].zoom=3.;pad.tab=1;
    d.play(&mut pad,vec![]);
    assert_eq!(pad.eyes.at[1],Eye::default());
    pad.start_sheet(0);
    assert_eq!(pad.eyes.at[0],Eye::default());
}

/// In the volume, the left button still turns, the others move, and paint falls under the brush.
#[test]
fn the_volume_zooms_and_is_painted_closer(){
    let mut pad=cat();
    pad.generate();
    assert_eq!(pad.tab,2);
    pad.tool=MODIFY;
    let mut d=Desk::new(&mut pad);
    let c=d.area.center();
    let angle=pad.angle;
    d.wheel(&mut pad,c+Vec2::new(100.,-60.),300.);
    let e=pad.eyes.at[VOLUME];
    assert!(e.zoom>2.&&e.shift.x< -100.&&e.shift.y>60.,"{e:?}");
    d.drag(&mut pad,Secondary,c,Vec2::new(60.,0.));
    assert!(pad.angle==angle&&pad.eyes.at[VOLUME].shift.x>e.shift.x+45.);
    d.drag(&mut pad,Primary,c,Vec2::new(60.,0.));
    assert!(pad.angle!=angle);
    // With a brush: the right button turns, the wheel button moves, the left one paints.
    pad.tool=PAINT;pad.both=false;pad.eyes.at[VOLUME]=Eye{zoom:3.,shift:Vec2::ZERO};
    let (angle,n)=(pad.angle,pad.paint.strokes.len());
    d.drag(&mut pad,Middle,c,Vec2::new(12.,0.));
    assert!(pad.angle==angle&&pad.paint.strokes.len()==n&&pad.eyes.at[VOLUME].shift.x>3.);
    d.drag(&mut pad,Secondary,c,Vec2::new(12.,0.));
    assert!(pad.angle!=angle&&pad.paint.strokes.len()==n);
    d.drag(&mut pad,Primary,c,Vec2::new(12.,0.));
    assert!(pad.paint.strokes.len()>n);
}

/// The two sides of the mouth sheet, and the wheel kept for a picture being placed.
#[test]
fn the_mouth_and_the_reference_keep_their_gestures(){
    let mut pad=cat();
    pad.add_mouth(pad.no_jaw().is_none());
    pad.tab=MOUTH;
    let mut d=Desk::new(&mut pad);
    let was=pad.desk.lens.unwrap();
    let left=Pos2::new(d.area.width()*0.27,300.);
    d.wheel(&mut pad,left,200.);
    let now=pad.desk.lens.unwrap();
    assert!(now[2]<was[2]*0.7,"{was:?} {now:?}");
    let mouth=pad.mouth.clone();
    d.drag(&mut pad,Secondary,left,Vec2::new(50.,0.));
    assert!(pad.desk.lens.unwrap()[0]<now[0]&&pad.mouth==mouth);
    let right=Pos2::new(d.area.width()*0.77,300.);
    d.wheel(&mut pad,right,200.);
    let e=pad.eyes.at[TALKING];
    assert!(e.zoom>1.5);
    d.drag(&mut pad,Middle,right,Vec2::new(50.,0.));
    assert!(pad.eyes.at[TALKING].shift.x>e.shift.x+35.);
    // Without a picture, the wheel zooms even with the tool of the pictures.
    pad.tab=0;pad.tool=REF;
    let c=d.area.center();
    d.wheel(&mut pad,c,200.);
    assert!(pad.eyes.at[0].zoom>1.5);
}

/// Two fingers on a tablet: the line the first one had begun goes away.
#[test]
fn two_fingers_zoom_and_leave_no_line(){
    let mut pad=cat();
    let mut d=Desk::new(&mut pad);
    pad.tool=0;
    let (views,steps)=(pad.views.clone(),pad.undo.len());
    let c=d.area.center();
    let touch=|id:u64,phase,pos|Event::Touch{device_id:egui::TouchDeviceId(1),id:egui::TouchId(id),phase,pos,force:None};
    use egui::TouchPhase::{End,Move,Start};
    let press=|pos,pressed|Event::PointerButton{pos,button:Primary,pressed,modifiers:Default::default()};
    d.play(&mut pad,vec![touch(1,Start,c),Event::PointerMoved(c),press(c,true)]);
    d.play(&mut pad,vec![touch(1,Move,c+Vec2::new(-9.,0.)),Event::PointerMoved(c+Vec2::new(-9.,0.))]);
    d.play(&mut pad,vec![touch(2,Start,c+Vec2::new(90.,0.))]);
    for k in 1..=8{
        let x=k as f32*10.;
        d.play(&mut pad,vec![touch(1,Move,c-Vec2::new(9.+x,0.)),touch(2,Move,c+Vec2::new(90.+x,0.)),Event::PointerMoved(c-Vec2::new(9.+x,0.))]);
    }
    d.play(&mut pad,vec![touch(2,End,c+Vec2::new(170.,0.))]);
    d.play(&mut pad,vec![touch(1,End,c-Vec2::new(89.,0.)),press(c-Vec2::new(89.,0.),false)]);
    for _ in 0..2{d.play(&mut pad,vec![]);}
    assert!(pad.eyes.at[0].zoom>1.3,"{:?}",pad.eyes.at[0]);
    assert!(pad.views==views&&pad.undo.len()==steps);
    d.drag(&mut pad,Primary,c,Vec2::new(30.,30.));
    assert_eq!(pad.views[0].len(),views[0].len()+1);
}

/// What the mouse does is written in each view, for the tool in hand.
#[test]
fn the_gestures_are_written_on_the_screen(){
    fn words(pad:&mut SketchPad)->String{
        fn read(s:&egui::Shape,t:&mut String){match s{egui::Shape::Text(x)=>{t.push_str(x.galley.text());t.push('\n');}egui::Shape::Vec(v)=>v.iter().for_each(|s|read(s,t)),_=>{}}}
        let ctx=egui::Context::default();
        let mut t=String::new();
        for _ in 0..2{
            let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(1000.,820.))),..Default::default()};
            let mut out=ctx.run_ui(input,|ui|{egui::CentralPanel::default().frame(egui::Frame::new()).show(ui,|ui|{
                if pad.tab==MOUTH{return pad.draw_mouth_sheet(ui)}
                let r=ui.max_rect();
                if pad.tab==2{pad.show_volume(ui);}else{pad.draw(ui);}
                pad.eye_bar(ui,r,if pad.tab==2{VOLUME}else{pad.tab});
            });});
            out.textures_delta.clear();
            t.clear();
            for s in &out.shapes{read(&s.shape,&mut t);}
        }
        t
    }
    let mut pad=cat();
    let hand="Bouton droit ou Espace + glisser : déplacer";
    assert!(words(&mut pad).contains(hand));
    pad.generate();pad.tool=MODIFY;
    let t=words(&mut pad);
    assert!(t.contains(hand)&&t.contains("Glisser : tourner"),"{t}");
    pad.tool=PAINT;
    let t=words(&mut pad);
    assert!(!t.contains(hand)&&t.contains("Bouton droit : tourner")&&t.contains("Espace + glisser : déplacer"),"{t}");
    pad.tool=MODIFY;pad.tab=0;
    pad.add_mouth(pad.no_jaw().is_none());pad.tab=MOUTH;
    assert_eq!(words(&mut pad).matches(hand).count(),2);
}
