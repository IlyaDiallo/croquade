use super::*;
use super::motion_tests::Screen;
use crate::mouth::{self,Mouth,SOUNDS};
use crate::solid::dist;

/// A big-headed dinosaur in one line, nose to the right.
fn rex()->crate::sketch::Lines{
    let body=crate::solid::pieces::flow(&[[20.,190.],[60.,176.],[100.,158.],[128.,128.],[146.,96.],[160.,66.],[186.,48.],[216.,48.],[250.,58.],[278.,72.],[284.,86.],[276.,98.],[246.,104.],[214.,108.],[200.,122.],[196.,150.],
        [184.,180.],[176.,204.],[180.,240.],[172.,268.],[192.,280.],[150.,280.],[150.,240.],[136.,212.],[100.,198.],[60.,196.],[20.,190.]]);
    let eye=(0..=16).map(|k|{let a=k as f32*std::f32::consts::TAU/16.;[204.+5.*a.cos(),62.+5.*a.sin()]}).collect();
    vec![body,eye]
}
fn pad(lines:crate::sketch::Lines,kind:usize,side:bool)->SketchPad{
    let mut p=SketchPad::blank();
    p.start([lines,vec![]],kind,side);
    p
}
fn drake()->SketchPad{
    let mut p=pad(rex(),0,true);
    p.add_mouth(true);
    p.mouth.as_mut().unwrap().line=vec![[280.,86.],[255.,86.],[228.,84.],[200.,92.]];
    p
}
fn tile(sheet:&mut image::RgbaImage,o:&Object3D,at:(u32,u32),zoom:f32){
    let mut o=o.clone();
    o.size=34.*zoom;o.width=2.;o.pos=[480.,270.];
    let d=crate::model::Drawing{strokes:vec![],objects:vec![o]};
    let im=crate::export::render_image(&d,&obj3d::Camera::default(),960);
    image::imageops::overlay(sheet,&image::imageops::crop_imm(&im,280,70,400,400).to_image(),(at.0*400) as i64,(at.1*400) as i64);
}
/// Jaws and drawn mouths, for the eye.
#[test]
#[ignore]
fn mouths_picture(){
    let mut sheet=image::RgbaImage::new(2000,2000);
    let mut row=0;
    let mut line=|p:&mut SketchPad,sounds:[u8;5],yaws:[f32;5],row:&mut u32|{
        let o=p.object().unwrap();
        for k in 0..5{
            let mut o=o.clone();o.rot=[yaws[k],0.,0.];mouth::say(&mut o,sounds[k]);
            tile(&mut sheet,&o,(k as u32,*row),1.);
        }
        *row+=1;
    };
    let mut p=drake();
    line(&mut p,[0,5,3,3,3],[0.,0.,0.,0.7,1.35],&mut row);
    p.paint.fill(crate::paint::LINE,None,Some([120,170,90,255]),None);
    p.tint=[60,90,200,255];
    line(&mut p,[0,4,6,3,3],[0.4,0.4,0.4,-0.6,2.6],&mut row);
    let mut p=pad(crate::anatomy::quadruped(),2,true);p.add_mouth(true);
    line(&mut p,[0,4,3,3,3],[0.,0.,0.,0.7,1.35],&mut row);
    let mut p=pad(crate::sketch::owl()[0].clone(),3,false);p.add_mouth(false);
    line(&mut p,[0,3,6,5,8],[0.,0.,-0.6,0.4,-1.2],&mut row);
    let mut p=pad(crate::anatomy::quadruped(),2,true);p.add_mouth(false);
    line(&mut p,[0,3,6,5,8],[0.,0.,0.4,0.8,-0.4],&mut row);
    sheet.save("shots/bouches.png").unwrap();
}

/// The same heads from close by.
#[test]
#[ignore]
fn mouths_close_picture(){
    let mut sheet=image::RgbaImage::new(1800,1200);
    let mut k=0;
    let mut put=|p:&mut SketchPad,yaw:f32,sound:u8,spot:[f32;2]|{
        let mut o=p.object().unwrap();
        o.rot=[yaw,0.,0.];mouth::say(&mut o,sound);o.size=170.;o.width=3.;o.pos=[480.,270.];
        let cam=FLAT;
        let c=crate::paint::view(&o,&cam).unwrap().spot(spot).unwrap();
        o.pos=[960.-c[0],540.-c[1]];
        let d=crate::model::Drawing{strokes:vec![],objects:vec![o]};
        let im=crate::export::render_image(&d,&cam,1440);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&im,495,180,450,450).to_image(),(k%4*450) as i64,(k/4*400) as i64);
        k+=1;
    };
    let mut p=drake();
    p.paint.fill(crate::paint::LINE,None,Some([120,170,90,255]),None);
    let spot=p.mouth_for().unwrap().line[1];
    for (y,s) in [(0.,0),(0.,3),(0.6,3),(1.3,3)]{put(&mut p,y,s,spot);}
    let mut p=pad(crate::sketch::owl()[0].clone(),3,false);p.add_mouth(false);
    p.mouth.as_mut().unwrap().size*=2.2;
    let spot=p.mouth_for().unwrap().at;
    for (y,s) in [(0.,3),(-0.5,5)]{put(&mut p,y,s,spot);}
    let mut p=pad(crate::anatomy::quadruped(),2,true);let n=p.views[0].len();p.add_mouth(true);
    assert_eq!(p.views[0].len(),n-1,"the mouth of the sample is taken over");
    let spot=p.mouth_for().unwrap().line[1];
    for (y,s) in [(0.,3),(0.7,3)]{put(&mut p,y,s,spot);}
    let mut p=pad(crate::anatomy::quadruped(),2,true);p.add_mouth(false);
    let spot=p.mouth_for().unwrap().at;
    for (y,s) in [(0.,3),(0.7,4),(0.,2),(0.,0)]{put(&mut p,y,s,spot);}
    sheet.save("shots/bouches-pres.png").unwrap();
}

fn app_with(p:SketchPad)->App{
    let mut a=super::motion_tests::app(vec![vec![]]);
    a.pad=Some(p);a
}
/// The volume, for one sound.
fn solid(o:&Object3D,sound:u8)->std::rc::Rc<crate::solid::Solid>{
    let mut o=o.clone();mouth::say(&mut o,sound);
    crate::solid::build(&o).unwrap()
}
/// Shut, the jaw leaves the volume as it was; open, only the bottom of the head goes down.
#[test]
fn a_jaw_opens_around_its_hinge(){
    let mut p=drake();
    let o=p.object().unwrap();
    let plain={let mut q=o.clone();q.mouth=None;crate::solid::build(&q).unwrap()};
    let shut=solid(&o,0);
    assert_eq!(plain.parts.len(),shut.parts.len());
    assert!(plain.parts.iter().zip(&shut.parts).all(|(a,b)|a.verts==b.verts&&a.tris==b.tris));
    assert_eq!(shut.details.len(),plain.details.len()+2,"its line shows on both flanks");
    let m=o.mouth.clone().unwrap();
    let (lips,hinge)=(m.line[0],m.line[3]);
    let reach=dist(lips,hinge);
    let mut last=0.;
    for sound in [9,8,4,3]{
        let s=solid(&o,sound);
        assert!(s.parts.iter().flat_map(|p|&p.verts).flatten().all(|v|v.is_finite()));
        // Every triangle still has its corners, and no part of the surface was lost.
        assert!(s.parts.iter().all(|p|p.tris.iter().flatten().all(|i|(*i as usize)<p.verts.len())));
        for piece in [mouth::INSIDE,mouth::TEETH,mouth::TONGUE]{
            let there=s.parts.iter().any(|p|p.piece==piece);
            assert!(there||piece==mouth::TONGUE&&sound==9,"{piece} for {sound}");
        }
        let mut lowest=0f32;
        for (a,b) in plain.parts[0].verts.iter().zip(&s.parts[0].verts){
            let q=[a[0],a[1]];
            let moved=obj3d::len(obj3d::sub(*a,*b));
            let up=q[0]>hinge[0]&&q[1]>lips[1].max(hinge[1])+0.2*reach;
            if up||dist(q,hinge)>reach*2.2{assert!(moved<1e-4,"{q:?} moved by {moved}");}
            assert!((a[2]-b[2]).abs()<1e-5,"it turns in the plane of the profile");
            if q[0]>hinge[0]+0.7*reach{lowest=lowest.max(a[1]-b[1]);}
        }
        assert!(lowest>last+0.02,"{sound}: {lowest} after {last}");
        last=lowest;
    }
    // Both flanks are the same.
    let s=solid(&o,3);
    let side=|f:f32|s.parts.iter().filter(|p|p.piece==mouth::TEETH).flat_map(|p|&p.verts).filter(|v|v[2]*f>0.).count();
    assert!(side(1.)>100&&side(1.)==side(-1.));
}
/// Colours stay on the jaw while it moves, brush strokes included.
#[test]
fn paint_goes_with_the_jaw(){
    use crate::paint::{Dab,PaintStroke,LINE};
    let mut p=drake();
    let m=p.mouth_for().unwrap();
    let mid=[(m.line[0][0]+m.line[1][0])*0.5,m.line[1][1]];
    // A vertical stroke across the mouth.
    let pts=(0..9).map(|k|Dab::new([mid[0],mid[1]+0.3-0.075*k as f32,-0.5],LINE)).collect();
    p.paint.strokes.push(PaintStroke{brush:0,color:[200,20,20,255],size:0.1,free:false,from:0.,total:0.,pts});
    p.paint.fill(LINE,None,Some([120,170,90,255]),None);
    let mut o=p.object().unwrap();
    assert!(matches!(mouth::colours(&o,&o.paint),std::borrow::Cow::Borrowed(_)));
    mouth::say(&mut o,3);
    let c=mouth::colours(&o,&o.paint);
    assert_eq!(c.strokes.len(),2,"cut by the mouth");
    assert_eq!(c.strokes[0].pts,o.paint.strokes[0].pts[..c.strokes[0].pts.len()],"the top does not move");
    let n=c.strokes[0].pts.len();
    assert!(c.strokes[1].pts[0].p[1]<o.paint.strokes[0].pts[n].p[1]-0.1);
    assert_eq!(c.fills.len(),4);
    // The chosen colours show.
    let cam=obj3d::Camera::default();
    o.rot=[0.6,0.,0.];
    let seen=|o:&Object3D,c:[u8;4]|obj3d::strokes(std::slice::from_ref(o),&cam).iter().any(|s|s.color==c);
    assert!(seen(&o,m.colors[0])&&seen(&o,m.colors[1])&&seen(&o,m.colors[2])&&seen(&o,[200,20,20,255]));
    mouth::say(&mut o,0);
    assert!(!seen(&o,m.colors[0]));
}
/// A drawn mouth lies on the face, hides with it, and shows on both flanks of a profile.
#[test]
fn a_drawn_mouth_lies_on_the_face(){
    let mut p=pad(crate::sketch::owl()[0].clone(),3,false);
    p.add_mouth(false);
    let o=p.object().unwrap();
    let cam=obj3d::Camera::default();
    let count=|o:&Object3D,sound:u8,yaw:f32|{let mut o=o.clone();o.rot=[yaw,0.,0.];mouth::say(&mut o,sound);mouth::render(&o,&cam).map(|v|v.len())};
    assert_eq!(count(&o,0,0.),[0,1],"closed, it is one line");
    let [flats,lines]=count(&o,3,0.);
    assert!(flats>40&&lines>=4,"{flats} {lines}");
    assert!(count(&o,3,0.8)[0]>20);
    assert_eq!(count(&o,3,std::f32::consts::PI),[0,0],"nothing from behind");
    let mut p=pad(crate::anatomy::quadruped(),2,true);
    p.add_mouth(false);
    let o=p.object().unwrap();
    assert!(o.mouth.as_ref().unwrap().half);
    for yaw in [0.,0.6,1.5,2.6,3.1]{assert!(count(&o,3,yaw)[0]>10,"at {yaw}");}
    assert_eq!(count(&o,3,-1.5),[0,0]);
    for s in 0..SOUNDS.len(){for half in [false,true]{
        let l=mouth::form(s).laid(half);
        assert!(!l.lines.is_empty()&&l.flats.iter().map(|f|&f.0).chain(&l.lines).flatten().flatten().all(|v|v.is_finite()));
    }}
}
/// From one image to the next, in the file, in the library and in the undo history.
#[test]
fn a_mouth_is_kept_everywhere(){
    let mut p=drake();
    let mut a=p.object().unwrap();a.pos=[400.,300.];
    let mut b=a.clone();
    mouth::say(&mut b,3);
    let half=crate::motion::between(&a,&b,0.4,0.);
    assert!(half.say==0&&half.face.mouth_open>0.3&&half.face.mouth_open<0.5);
    assert_eq!(crate::motion::between(&a,&b,0.6,0.).say,3);
    assert!(obj3d::strokes(std::slice::from_ref(&a),&obj3d::Camera::default())!=obj3d::strokes(std::slice::from_ref(&half),&obj3d::Camera::default()));
    let app=super::motion_tests::app(vec![vec![a.clone()],vec![b.clone()]]);
    let light=crate::motion::fold(&app.project);
    assert_eq!(light.looks.len(),1,"the mouth is written once");
    let mut back:Project=serde_json::from_str(&serde_json::to_string(&light).unwrap()).unwrap();
    crate::motion::unfold(&mut back).unwrap();
    let read=&back.panels[1].sketch.objects[0];
    assert!(read.mouth==b.mouth&&read.say==3&&read.face.mouth_open==b.face.mouth_open&&read.ink==b.ink);
    // A new look keeps the sound of each image.
    let mut new=a.clone();new.mouth.as_mut().unwrap().fangs=3;
    let mut c=b.clone();crate::motion::wear(&mut c,&new);
    assert!(c.say==3&&c.face.mouth_open==b.face.mouth_open&&c.mouth==new.mouth);
    // Opened again in the workshop, it is where it was.
    let mut again=SketchPad::blank();
    assert!(again.open(&b,None));
    let (m,n)=(again.object().unwrap().mouth.unwrap(),a.mouth.clone().unwrap());
    assert!(m.line.iter().zip(&n.line).all(|(p,q)|dist(*p,*q)<1e-3)&&m.forms==n.forms);
    // Older files have no mouth at all.
    let mut v=serde_json::to_value(&a).unwrap();
    v.as_object_mut().unwrap().remove("mouth");
    assert!(serde_json::from_value::<Object3D>(v).unwrap().mouth.is_none());
    // Moving the head takes it along; undo brings it back.
    let before=p.mouth.clone().unwrap();
    p.tab=0;
    let start=p.draft();p.checkpoint();
    p.grab=Some(Grab{line:0,handle:[0,0],push:false,from:[0.;2],frame:[0.;4],start});
    p.drag_to([4.,1.]);p.drag_to([9.,-6.]);
    p.grab=None;
    let now=p.mouth.clone().unwrap();
    assert!((now.line[3][0]-before.line[3][0]-9.).abs()<1e-3&&(now.line[0][1]-before.line[0][1]+6.).abs()<1e-3);
    p.undo_step(false);
    assert_eq!(p.mouth.as_ref(),Some(&before));
}
#[test]
fn words_become_shapes(){
    let say=|t:&str|mouth::spell(t).iter().map(|k|SOUNDS[*k as usize].0).collect::<Vec<_>>().join("|");
    assert_eq!(say("maman"),"M B P|A|M B P|A|Repos");
    assert_eq!(say("Bonjour"),"M B P|O|S Z CH J|OU U|L N T D R|Repos");
    assert_eq!(say("vous"),"F V|OU U|Repos");
    assert_eq!(say("été"),"É È|L N T D R|É È|Repos");
    assert_eq!(say("bateau, chat"),"M B P|A|L N T D R|O|Repos|S Z CH J|A|Repos");
    assert!(mouth::spell(" …!").is_empty());
}
/// The editor with a real pointer, for both kinds of mouth.
#[test]
fn the_mouth_editor_answers_the_mouse(){
    let mut app=app_with(pad(rex(),0,true));
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,1000.);s.play(&mut app,vec![]);
    s.click(&mut app,"👄 Bouche");
    assert_eq!(app.pad.as_ref().unwrap().tab,MOUTH);
    s.click(&mut app,"Mâchoire articulée");
    let get=|app:&App|app.pad.as_ref().unwrap().mouth.clone();
    let m=get(&app).unwrap();
    assert!(m.jaw&&m.line.len()==4&&m.line[0][0]>270.&&m.line[3][0]<m.line[0][0]-20.,"{:?}",m.line);
    // The hinge follows the pointer: its label is just above it.
    let label=s.texts.iter().find(|t|t.0=="Articulation").unwrap().1;
    s.drag(&mut app,label.center_bottom()+Vec2::new(0.,12.),Vec2::new(-40.,10.));
    let n=get(&app).unwrap();
    assert!(n.line[3][0]<m.line[3][0]-1.&&n.line[3][1]>m.line[3][1]&&n.line[0]==m.line[0],"{:?} {:?}",m.line,n.line);
    // A card chooses the sound.
    s.click(&mut app,"I");
    assert_eq!(app.pad.as_ref().unwrap().sound,5);
    s.click(&mut app,"Annuler");
    assert_eq!(get(&app).unwrap().line,m.line);
    // Trying a word makes the mouth move, then it stops by itself.
    s.click(&mut app,"▶ Faire dire");
    assert!(app.pad.as_ref().unwrap().desk.saying.is_some());
    for _ in 0..40{s.play(&mut app,vec![]);}
    assert!(app.pad.as_ref().unwrap().desk.saying.is_none());
    // The other kind: drawn by hand for one sound.
    s.click(&mut app,"Bouche dessinée");
    assert!(!get(&app).unwrap().jaw);
    s.click(&mut app,"O");
    s.click(&mut app,"Dessiner");
    let area=Pos2::new(400.,400.);
    s.drag(&mut app,area,Vec2::new(90.,20.));
    let m=get(&app).unwrap();
    assert_eq!(m.forms.iter().map(|f|f.lines.len()).collect::<Vec<_>>(),[0,0,0,0,0,0,1,0,0,0]);
    s.click(&mut app,"Revenir aux réglages");
    assert!(get(&app).unwrap().forms[6].lines.is_empty());
    s.click(&mut app,"Pousser");
    let c=app.pad.as_ref().unwrap();
    let _=c;
    s.drag(&mut app,area,Vec2::new(12.,12.));
    assert!(!get(&app).unwrap().forms[6].lines.is_empty(),"pushing turns it into lines");
    // Placed in the case, it speaks there.
    s.click(&mut app,"Calculer la 3D");
    let at=s.texts.iter().any(|t|t.0=="Ajouter au dessin");
    assert!(at);
    s.size=Vec2::new(1500.,3600.);for _ in 0..2{s.play(&mut app,vec![]);}
    s.click(&mut app,"Ajouter au dessin");
    assert!(app.pad.is_none());
    let o=&app.target().unwrap().objects[0];
    assert!(o.mouth.is_some()&&o.say==0);
    s.click(&mut app,"É È");
    assert_eq!(app.target().unwrap().objects[0].say,4);
}
/// Library models: a jaw of their own, or the mouth of a face taken over.
#[test]
fn library_models_speak_too(){
    let open=|id:&str|{let mut p=SketchPad::blank();p.open(&Object3D::new(obj3d::find(id).unwrap(),[480.,270.],[40,43,56,255]),None);p};
    let mut rex=open("trex");
    let wide=rex.object().unwrap().face.mouth_open;
    assert!(wide>0.4,"without a mouth of its own nothing changes");
    assert!(rex.no_jaw().is_none());
    rex.add_mouth(true);
    let o=rex.object().unwrap();
    assert!(mouth::articulated(&o)&&o.mouth.as_ref().unwrap().line.is_empty());
    let cam=obj3d::Camera::default();
    let shape=|k:u8|{let mut o=o.clone();mouth::say(&mut o,k);obj3d::strokes(std::slice::from_ref(&o),&cam).to_vec()};
    assert!(shape(0)!=shape(3));
    let mut man=open("studio_adulte");
    assert!(man.no_jaw().is_some());
    // The same person, with a face this time.
    let mut faced=Object3D::new(obj3d::find("studio_adulte").unwrap(),[480.,270.],[0,0,0,255]);
    faced.blank_face=false;
    let mut face=SketchPad::blank();face.open(&faced,None);
    let n=face.views[0].len();
    face.add_mouth(false);
    assert!(face.views[0].len()<n,"its own mouth is replaced");
    man.add_mouth(false);
    for p in [&mut face,&mut man]{
        let head=p.head_spots().unwrap();
        let at=p.mouth.as_ref().unwrap().at;
        assert!(at[1]<head[0][1]&&at[1]>head[1][1]&&(at[0]-head[0][0]).abs()<4.,"on the face: {at:?} {head:?}");
        let mut o=p.object().unwrap();mouth::say(&mut o,3);
        assert!(mouth::render(&o,&cam)[0].len()>10);
    }
    // Directly from the library, a sound is only a pose.
    let mut o=faced;
    let before=obj3d::strokes(std::slice::from_ref(&o),&cam).to_vec();
    assert!(mouth::speaks(&o));
    mouth::say(&mut o,6);
    assert!(before!=obj3d::strokes(std::slice::from_ref(&o),&cam).to_vec());
    let _=Mouth::new(false);
}
/// Every opening of the jaw of a painted model is quick enough to speak in real time.
#[test]
fn a_jaw_is_quick(){
    let mut p=drake();
    p.paint.fill(crate::paint::LINE,None,Some([120,170,90,255]),None);
    let o=p.object().unwrap();
    let cam=obj3d::Camera::default();
    let t=std::time::Instant::now();
    for k in 1..=24{let mut o=o.clone();o.face.mouth_open=k as f32/24.;obj3d::strokes(std::slice::from_ref(&o),&cam);}
    let ms=t.elapsed().as_secs_f32()*1000./24.;
    println!("{ms} ms");
    assert!(ms<150.,"{ms}");
}
/// Every library model takes each kind of mouth, with the pointer going over the whole sheet.
#[test]
fn library_models_open_in_the_mouth_editor(){
    for t in obj3d::shelf(){
        for kind in ["Mâchoire articulée","Bouche dessinée"]{
            let mut p=SketchPad::blank();
            if !p.open(&Object3D::new(t,[480.,270.],[40,43,56,255]),None){continue}
            let (jaw,own)=(kind.starts_with('M'),p.no_jaw().is_none());
            let mut app=app_with(p);
            let mut s=Screen::new(&mut app);
            s.size=Vec2::new(1500.,1000.);s.play(&mut app,vec![]);
            s.click(&mut app,"👄 Bouche");
            s.click(&mut app,kind);
            assert_eq!(app.pad.as_ref().unwrap().mouth.is_some(),!jaw||own,"{} {kind}",t.id);
            for y in 0..6{for x in 0..8{s.play(&mut app,vec![egui::Event::PointerMoved(Pos2::new(240.+x as f32*160.,70.+y as f32*150.))]);}}
            // Pulling on the sheet, on the volume, then every sound and the other views.
            for at in [Pos2::new(560.,400.),Pos2::new(700.,300.),Pos2::new(1200.,400.)]{s.drag(&mut app,at,Vec2::new(30.,20.));}
            if app.pad.as_ref().unwrap().mouth.is_some(){
                for k in [0,3,9]{s.click(&mut app,SOUNDS[k].0);}
                s.click(&mut app,"▶ Faire dire");
                for _ in 0..4{s.play(&mut app,vec![]);}
            }
            s.click(&mut app,"Calculer la 3D");
            for _ in 0..2{s.play(&mut app,vec![]);}
            for _ in 0..3{app.pad.as_mut().unwrap().undo_step(false);s.play(&mut app,vec![]);}
        }
    }
}
use crate::mouth::croc;
fn gator()->SketchPad{let mut p=pad(croc(),2,true);p.add_mouth(true);p}
/// How far the outline of a volume is from the one that was drawn.
fn away(o:&Object3D,s:&crate::solid::Solid)->f32{
    let ink=crate::solid::profile::ink(o);
    let b=crate::sketch::bounds(&ink);
    let reach=(b[2]-b[0]).max(b[3]-b[1]);
    s.parts.iter().filter(|p|p.piece<mouth::INSIDE).flat_map(|p|p.tris.iter().map(move|t|t.map(|i|p.verts[i as usize]))).flat_map(|t|[t[0],obj3d::lerp(t[0],t[1],0.5),obj3d::lerp(t[1],t[2],0.5)])
        .filter(|v|!ink.iter().any(|l|l.len()>3&&crate::solid::contains(l,[v[0],v[1]])))
        .map(|v|ink.iter().flat_map(|l|l.windows(2)).map(|w|{
            let (e,q)=([w[1][0]-w[0][0],w[1][1]-w[0][1]],[v[0]-w[0][0],v[1]-w[0][1]]);
            let f=((q[0]*e[0]+q[1]*e[1])/(e[0]*e[0]+e[1]*e[1]).max(1e-9)).clamp(0.,1.);
            dist(q,[e[0]*f,e[1]*f])
        }).fold(f32::MAX,f32::min)).fold(0.,f32::max)/reach
}
#[test]
#[ignore]
fn open_mouths_picture(){
    let mut sheet=image::RgbaImage::new(2000,1600);
    let mut p=gator();
    let m=p.mouth.clone().unwrap();
    println!("{:?} {:?} {:?} {} {}",p.head_spots(),m.line,m.low,m.drawn,m.most);
    let still=p.mouth_for().unwrap().still();
    for row in 0..4{
        if row==2{p.paint.fill(crate::paint::LINE,None,Some([120,170,90,255]),None);p.tint=[60,90,200,255];}
        let o=p.object().unwrap();
        for k in 0..5{
            let mut o=o.clone();
            o.rot=[[0.,0.7,0.5,1.35][row],0.,0.];
            o.face.mouth_open=[0.,0.3,still,0.9,1.][k];
            o.size=if row==3{40.}else{44.};o.width=2.;o.pos=[if row==3{580.}else{390.},270.];
            let im=crate::export::render_image(&crate::model::Drawing{strokes:vec![],objects:vec![o]},&FLAT,960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&im,430,70,400,400).to_image(),k as i64*400,row as i64*400);
        }
    }
    sheet.save("shots/gueules.png").unwrap();
}
/// The mouth of an open drawing is its notch; the volume shuts, and gives the drawing back.
#[test]
fn a_mouth_drawn_open_is_understood(){
    let mut p=gator();
    let m=p.mouth.clone().unwrap();
    assert!(dist(m.line[1],[219.,142.])<4.&&dist(m.line[0],[256.,119.])<7.&&dist(m.low[0],[283.,128.])<8.,"{:?} {:?}",m.line,m.low);
    assert!(m.drawn>0.2&&m.drawn<0.6&&m.most>m.drawn,"{} {}",m.drawn,m.most);
    let o=p.object().unwrap();
    assert!((o.face.mouth_open-o.mouth.as_ref().unwrap().still()).abs()<1e-5);
    let d=away(&o,&crate::solid::build(&o).unwrap());
    // Rounding a drawing into a volume moves its sharpest corners a little, mouth or not.
    let usual={let mut q=o.clone();q.mouth=None;away(&o,&crate::solid::build(&q).unwrap())};
    assert!(d<0.03,"as it was drawn: {d} {usual}");
    // The lowest point of the front of the jaw: up when shut, down when wide open.
    let mm=o.mouth.clone().unwrap();
    let front=|s:&crate::solid::Solid|s.parts.iter().filter(|p|p.piece<mouth::INSIDE).flat_map(|p|&p.verts).filter(|v|v[0]>mm.line[0][0]).map(|v|v[1]).fold(f32::MAX,f32::min);
    let at=|f:f32|{let mut o=o.clone();o.face.mouth_open=f;let s=crate::solid::build(&o).unwrap();
        assert!(s.parts.iter().flat_map(|p|&p.verts).flatten().all(|v|v.is_finite()));front(&s)};
    let (shut,still,wide)=(at(0.),at(mm.still()),at(1.));
    assert!(shut>still+0.2&&still>wide+0.02,"{shut} {still} {wide}");
}
/// A shaky hand, strokes drawn apart or the other way round, a shorter or a longer jaw.
#[test]
fn open_mouths_of_all_kinds(){
    let shaky=|l:&[[f32;2]],by:f32|crate::solid::resample(l,240).iter().enumerate().map(|(i,p)|[p[0]+by*(i as f32*2.4).sin(),p[1]+by*(i as f32*3.7).cos()]).collect::<Vec<_>>();
    let body=croc()[0].clone();
    let mut cases=vec![vec![shaky(&body,0.35)],vec![shaky(&body,0.6)],vec![body.iter().rev().copied().collect()]];
    let half=body.len()/2;
    cases.push(vec![body[..half].to_vec(),body[half-1..].to_vec()]);
    let mut turned=body.clone();turned.pop();turned.rotate_left(half);turned.push(turned[0]);
    cases.push(vec![turned]);
    // The upper jaw is the longest.
    let tail=(0..body.len()).min_by(|a,b|body[*a][0].total_cmp(&body[*b][0])).unwrap();
    cases.push(vec![body.iter().enumerate().map(|(i,p)|if i>tail&&p[0]>225.{[225.+(p[0]-225.)*0.35,p[1].max(142.+(p[1]-142.)*0.35)]}else{*p}).collect()]);
    for (n,lines) in cases.into_iter().enumerate(){
        let mut p=pad(lines,2,true);p.add_mouth(true);
        let m=p.mouth.clone().unwrap();
        assert!(!m.low.is_empty()&&dist(m.line[1],[219.,142.])<6.&&m.line[0][1]<m.low[0][1],"{n}: {:?} {:?}",m.line,m.low);
        let o=p.object().unwrap();
        let d=away(&o,&crate::solid::build(&o).unwrap());
        assert!(d<0.035,"{n}: {d}");
        for sound in [0,3]{let s=solid(&o,sound);assert!(s.parts.iter().flat_map(|p|&p.verts).flatten().all(|v|v.is_finite()&&v.abs()<30.));}
    }
}
/// Hollows that are no mouth: under the head of the dinosaur, between legs, on a shut drawing.
#[test]
fn a_shut_mouth_is_not_taken_for_an_open_one(){
    for (lines,kind) in [(rex(),0),(crate::anatomy::quadruped(),2),(rex(),2)]{
        let mut p=pad(lines,kind,true);p.add_mouth(true);
        let m=p.mouth.unwrap();
        assert!(m.low.is_empty()&&m.drawn==0.,"{kind}: {:?} {:?}",m.line,m.low);
    }
}
/// Paint laid on the open drawing stays where it is, and goes up with the jaw when it shuts.
#[test]
fn paint_on_an_open_mouth(){
    use crate::paint::{Dab,PaintStroke,LINE};
    let mut p=gator();
    let m=p.mouth_for().unwrap();
    let chin=[m.low[0][0]-0.2,m.low[0][1]-0.3];
    let pts=(0..5).map(|k|Dab::new([chin[0]-0.05*k as f32,chin[1],-0.2],LINE)).collect::<Vec<_>>();
    p.paint.strokes.push(PaintStroke{brush:0,color:[200,20,20,255],size:0.1,free:false,from:0.,total:0.,pts:pts.clone()});
    let mut o=p.object().unwrap();
    let gap=|a:&Paint2,b:&[Dab]|a.strokes[0].pts.iter().zip(b).map(|(p,q)|obj3d::len(obj3d::sub(p.p,q.p))).fold(0.,f32::max);
    assert!(gap(&mouth::colours(&o,&o.paint),&pts)<0.02,"{}",gap(&mouth::colours(&o,&o.paint),&pts));
    o.face.mouth_open=0.;
    assert!(mouth::colours(&o,&o.paint).strokes[0].pts[0].p[1]>pts[0].p[1]+0.1);
}
use crate::paint::Paint as Paint2;
/// Whatever is done with the handles, the mouth stays a mouth.
#[test]
fn no_handle_breaks_the_mouth(){
    let whole=|m:&Mouth|{
        let l=&m.line;
        let n=l.len()-1;
        let e=[l[0][0]-l[n][0],l[0][1]-l[n][1]];
        assert!(e[0]>1.,"lips behind the hinge {l:?}");
        let along:Vec<f32>=l.iter().map(|p|(p[0]-l[n][0])*e[0]+(p[1]-l[n][1])*e[1]).collect();
        assert!(along.windows(2).all(|w|w[0]>w[1]),"folded {l:?}");
    };
    for lines in [rex(),croc()]{
        let mut app=app_with({let mut p=pad(lines,2,true);p.tab=MOUTH;p});
        let mut s=Screen::new(&mut app);
        s.size=Vec2::new(1500.,1000.);s.play(&mut app,vec![]);
        s.click(&mut app,"Mâchoire articulée");
        let open=!app.pad.as_ref().unwrap().mouth.as_ref().unwrap().low.is_empty();
        let first=app.pad.as_ref().unwrap().mouth.clone();
        for name in [if open{"Lèvre du haut"}else{"Lèvres"},"Articulation","Lèvre du bas","Ouverture maximale"]{
            for d in [[-300.,0.],[200.,150.],[0.,-200.],[-150.,180.],[-60.,-20.],[30.,300.]]{
                app.pad.as_mut().unwrap().mouth=first.clone();s.play(&mut app,vec![]);
                let Some(at)=s.texts.iter().find(|t|t.0==name).map(|t|t.1.center_bottom()+Vec2::new(0.,12.)) else{assert!(!open);continue};
                s.drag(&mut app,at,Vec2::new(d[0],d[1]));
                let p=app.pad.as_mut().unwrap();
                let m=p.mouth.as_ref().unwrap();
                whole(m);
                assert_eq!(open,!m.low.is_empty());
                let o=p.object().unwrap();
                for sound in [0,3]{
                    let v=solid(&o,sound);
                    assert!(!v.parts.is_empty()&&v.parts.iter().flat_map(|p|&p.verts).flatten().all(|v|v.is_finite()&&v.abs()<30.),"{name} {d:?}");
                }
            }
        }
    }
}
/// The box takes the open mouth away and finds it again; it is kept in the file.
#[test]
fn an_open_mouth_can_be_refused(){
    let mut app=app_with({let mut p=pad(croc(),2,true);p.tab=MOUTH;p});
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,1000.);s.play(&mut app,vec![]);
    s.click(&mut app,"Mâchoire articulée");
    let get=|app:&App|app.pad.as_ref().unwrap().mouth.clone().unwrap();
    let m=get(&app);
    assert!(!m.low.is_empty());
    s.click(&mut app,"Gueule dessinée ouverte");
    assert!(get(&app).low.is_empty()&&get(&app).line.len()==4&&get(&app).drawn==0.);
    s.click(&mut app,"Gueule dessinée ouverte");
    let n=get(&app);
    assert!(dist(n.low[0],m.low[0])<0.1&&n.drawn>0.);
    let o=app.pad.as_mut().unwrap().object().unwrap();
    let back:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
    assert!(back.mouth==o.mouth);
    let mut again=SketchPad::blank();
    assert!(again.open(&back,None));
    let r=again.object().unwrap().mouth.unwrap();
    assert!(dist(r.low[0],o.mouth.as_ref().unwrap().low[0])<0.02&&(r.drawn-o.mouth.as_ref().unwrap().drawn).abs()<0.01);
}
