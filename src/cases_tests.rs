// Checks of the cases: inserting them anywhere, moving them, and their surface.
use super::motion_tests::{app,painted_rex,Screen};
use super::*;
use crate::still::{Picture,Still};
use image::{Rgba,RgbaImage};

fn names(app:&App)->Vec<String>{app.project.panels.iter().map(|p|p.title.clone()).collect()}
fn named(n:usize)->App{
    let mut app=app(vec![vec![];n]);
    for (i,p) in app.project.panels.iter_mut().enumerate(){p.title=["A","B","C","D","E","F"][i].into();}
    app
}
/// Where the picture of a case is, from the number in its corner.
fn thumb_at(s:&Screen,n:usize,last:bool)->Pos2{
    let text=n.to_string();
    let mut list=s.texts.iter().filter(|t|t.0==text&&t.1.height()<16.);
    let r=if last{list.next_back()}else{list.next()};
    r.unwrap_or_else(||panic!("no case {n}")).1.min+Vec2::new(60.,40.)
}
fn half(top:[u8;4],low:[u8;4],w:u32,h:u32)->RgbaImage{RgbaImage::from_fn(w,h,|_,y|Rgba(if y<h/2{top}else{low}))}
fn film(app:&App,i:usize,w:u32)->RgbaImage{
    let s=app.project.film_sequence().into_iter().find(|s|s.panel==i).unwrap();
    export::render_shot(&app.project,s,w)
}
fn azure()->Still{Still{color:[126,176,214],..Still::blank()}}
const RED:[u8;4]=[200,30,30,255];
const BLUE:[u8;4]=[20,40,220,255];

#[test]
fn cases_are_dragged_to_another_place(){
    let mut app=named(4);
    let mut s=Screen::new(&mut app);
    let go=|app:&mut App,s:&mut Screen,from:usize,to:Pos2|{let a=thumb_at(s,from,false);s.drag(app,a,to-a);};
    // The third one before the first.
    let to=thumb_at(&s,1,false)-Vec2::new(40.,0.);go(&mut app,&mut s,3,to);
    assert_eq!(names(&app),["C","A","B","D"]);
    assert!(app.sel_panel==0&&app.case_drag.is_none());
    // The first one after the third.
    let to=thumb_at(&s,3,false)+Vec2::new(90.,0.);go(&mut app,&mut s,1,to);
    assert_eq!(names(&app),["A","B","C","D"]);
    assert_eq!(app.sel_panel,2);
    app.do_undo();assert_eq!(names(&app),["C","A","B","D"]);
    app.do_undo();assert_eq!(names(&app),["A","B","C","D"]);
    // A little further, or far away: nothing moves, and nothing to undo.
    for _ in 0..2{s.play(&mut app,vec![]);}
    let undo=app.undo.len();
    let a=thumb_at(&s,2,false);
    s.drag(&mut app,a,Vec2::new(30.,0.));s.drag(&mut app,a,Vec2::new(0.,-900.));
    assert!(names(&app)==["A","B","C","D"]&&app.undo.len()==undo);
    // A click still chooses.
    s.drag(&mut app,a,Vec2::ZERO);assert_eq!(app.sel_panel,1);
    // The same with the big pictures of the board.
    app.sb_view=SbView::Sheet;for _ in 0..3{s.play(&mut app,vec![]);}
    let big:Vec<Pos2>=(1..=4).map(|n|{
        let l:Vec<_>=s.texts.iter().filter(|t|t.0==n.to_string()&&t.1.height()<16.).map(|t|t.1.min).collect();
        *l.iter().min_by(|a,b|a.y.total_cmp(&b.y)).unwrap()+Vec2::new(60.,60.)
    }).collect();
    s.drag(&mut app,big[0],big[2]+Vec2::new(150.,0.)-big[0]);
    assert_eq!(names(&app),["B","C","A","D"]);
    assert!(app.sb_view==SbView::Sheet);
}

#[test]
fn cases_are_inserted_anywhere(){
    let mut app=app(vec![vec![painted_rex()],vec![],vec![]]);
    app.project.panels[2].title="La fin".into();
    app.renumber();
    // Before the first, with its models; between two others, with the models of the one before.
    app.insert_case(0);
    assert_eq!(names(&app),["Case 1","Case 2","Case 3","La fin"]);
    assert!(app.sel_panel==0&&app.panel().sketch.objects.len()==1);
    app.insert_case(2);
    assert!(app.sel_panel==2&&app.panel().sketch.objects.len()==1&&app.project.panels.len()==5);
    app.do_undo();app.do_undo();assert_eq!(app.project.panels.len(),3);
    // With the pointer: the « + » before the second case, without any menu.
    let mut s=Screen::new(&mut app);
    let plus=|s:&Screen,k:usize|{let mut v:Vec<_>=s.texts.iter().filter(|t|t.0=="✚").map(|t|t.1.center()).collect();v.sort_by(|a,b|a.x.total_cmp(&b.x));assert_eq!(v.len(),s.texts.iter().filter(|t|t.0=="✚").count());v[k]};
    let p=plus(&s,1);s.drag(&mut app,p,Vec2::ZERO);
    assert_eq!(names(&app),["Case 1","Case 2","Case 3","La fin"]);
    assert!(app.sel_panel==1&&app.panel().still.is_none()&&app.panel().sketch.objects.len()==1);
    // A coloured case with models goes on in the next one; one with nothing else is passed over.
    app.project.panels[1].still=Some(azure());
    for _ in 0..2{s.play(&mut app,vec![]);}
    s.click(&mut app,"✚ Case après");
    assert!(app.sel_panel==2&&app.panel().still==Some(azure())&&app.panel().sketch.objects.len()==1&&app.panel().camera.ground_line);
    app.project.panels[2].sketch.objects.clear();app.project.panels[2].title="Écran".into();app.project.panels[1].still=None;
    for _ in 0..2{s.play(&mut app,vec![]);}
    s.click(&mut app,"✚ Case après");
    assert!(app.sel_panel==3&&app.panel().still.is_none()&&app.panel().sketch.objects.len()==1);
    // From the buttons on the side.
    app.select_panel(0);for _ in 0..2{s.play(&mut app,vec![]);}
    s.click(&mut app,"✚ Case avant");
    assert!(app.sel_panel==0&&app.project.panels.len()==7&&names(&app)[3]=="Écran");
    // The last card of the list.
    s.size.x=2600.;for _ in 0..3{s.play(&mut app,vec![]);}
    s.click(&mut app,"✚\nNouvelle case");
    assert!(app.sel_panel==7);
    s.click(&mut app,"✚\nNouvelle case");
    assert!(app.sel_panel==8&&app.project.panels.len()==9);
    // Removed with a right click on its picture, and brought back.
    let (at,all)=(thumb_at(&s,2,false),names(&app));
    let press=|pressed|egui::Event::PointerButton{pos:at,button:egui::PointerButton::Secondary,pressed,modifiers:Default::default()};
    s.play(&mut app,vec![egui::Event::PointerMoved(at)]);s.play(&mut app,vec![press(true)]);s.play(&mut app,vec![press(false)]);
    for _ in 0..2{s.play(&mut app,vec![]);}
    s.click(&mut app,"🗑 Supprimer cette case");
    assert!(app.project.panels.len()==8&&app.sel_panel==1);
    app.do_undo();assert_eq!(names(&app),all);
}

/// The colour is under the pencil, on the sheet, in the film, on the board.
#[test]
fn a_coloured_case_is_drawn_on(){
    let mut app=app(vec![vec![painted_rex()]]);
    app.keep_objects=false;app.insert_case(1);app.tool=Tool::Pen;
    app.project.panels[1].still=Some(azure());app.project.panels[1].camera.ground_line=false;
    let mut s=Screen::new(&mut app);
    app.color=Color32::WHITE;app.pen_size=30.;
    let r=app.last_view;
    s.drag(&mut app,r.lerp_inside(Vec2::new(0.3,0.5)),Vec2::new(r.width()*0.4,0.));
    assert_eq!(app.panel().sketch.strokes.len(),1);
    let im=film(&app,1,960);
    let c=azure().color;
    assert_eq!(im.get_pixel(480,100).0[..3],c);
    assert_eq!(im.get_pixel(480,500).0[..3],c,"no ground line");
    assert_eq!(im.get_pixel(480,270).0,[255;4]);
    let blue=Color32::from_rgb(c[0],c[1],c[2]);
    let on=|s:&Screen,r:Rect|s.shapes.iter().any(|(_,x)|matches!(x,egui::Shape::Rect(q) if q.fill==blue&&q.rect.contains_rect(r.shrink(2.))));
    assert!(on(&s,app.last_view));
    // The other case hasn't changed, and the film shows the screen for its length.
    assert_eq!(film(&app,0,960).get_pixel(480,20).0,[255;4]);
    assert_eq!(app.project.film_sequence().iter().filter(|s|s.panel==1).count(),24);
    // Half seen: the white of the paper comes through, the same in the film and on the screen.
    app.project.panels[1].still=Some(Still{alpha:0.5,..azure()});
    let half=film(&app,1,960).get_pixel(480,100).0;
    for k in 0..3{assert!((half[k] as f32-(c[k] as f32+255.)*0.5).abs()<=1.,"{half:?}");}
    // Back to white paper from the panel, with undo.
    for _ in 0..2{s.play(&mut app,vec![]);}
    s.click(&mut app,"Page blanche");assert!(app.panel().still.is_none());
    app.do_undo();assert!(app.panel().still==Some(Still{alpha:0.5,..azure()}));
}

/// The opacity is set in the panel of any case, models or not, and is kept with the project.
#[test]
fn the_surface_is_set_on_any_case(){
    let mut app=app(vec![vec![painted_rex()]]);
    let pic=Picture::new(half(RED,BLUE,96,54)).unwrap();
    app.project.panels[0].still=Some(Still{color:[10,200,10],picture:Some(pic),..Still::blank()});
    let mut s=Screen::new(&mut app);
    let full=film(&app,0,960);
    assert_eq!(full.get_pixel(5,5).0,RED);
    // The two sliders: the one of the colour, then the one of the image.
    let mut at:Vec<Pos2>=s.texts.iter().filter(|t|t.0=="Opacité").map(|t|t.1.left_center()).collect();
    at.sort_by(|a,b|a.y.total_cmp(&b.y));
    assert_eq!(at.len(),2);
    let numbers:Vec<Pos2>=at.iter().map(|q|s.texts.iter().filter(|t|t.0==" %"&&(t.1.center().y-q.y).abs()<6.).map(|t|t.1.left_center()).next().unwrap()).collect();
    for (k,n) in numbers.iter().enumerate(){
        let before=app.undo.len();
        s.drag(&mut app,*n-Vec2::new(44.,0.),Vec2::new(-45.,0.));
        let t=app.panel().still.clone().unwrap();
        let v=[t.alpha,t.picture_alpha];
        assert!(v[k]>0.2&&v[k]<0.8&&(k==1||v[1]==1.),"{v:?}");
        assert_eq!(app.undo.len(),before+1,"one step to undo");
    }
    let t=app.panel().still.clone().unwrap();
    let p=film(&app,0,960).get_pixel(5,5).0;
    for k in 0..3{
        let under=[10.,200.,10.][k]*t.alpha+255.*(1.-t.alpha);
        let want=RED[k] as f32*t.picture_alpha+under*(1.-t.picture_alpha);
        assert!((p[k] as f32-want).abs()<=2.5,"{p:?} {want}");
    }
    // Saved with the project; cases made before had no opacity and stay as they were.
    let back:Panel=serde_json::from_str(&serde_json::to_string(app.panel()).unwrap()).unwrap();
    assert!(back.still==app.panel().still);
    let old:Still=serde_json::from_str(r#"{"color":[1,2,3],"fill":true}"#).unwrap();
    assert!(old==Still{color:[1,2,3],fill:true,..Still::blank()});
    assert_eq!(app.panel().sketch.objects.len(),1);
}

#[test]
fn an_image_is_placed_whole_or_fills_the_screen(){
    let at=|s:&Still,x:u32,y:u32|{let mut im=RgbaImage::new(960,540);s.lay(&mut im,[0,0,960,540]);im.get_pixel(x,y).0};
    for (w,h) in [(300,300),(200,600),(1600,400)]{
        let mut s=Still::image(Picture::new(half(RED,BLUE,w,h)).unwrap());
        s.color=[1,2,3];
        let k=(960./w as f32).min(540./h as f32);
        let (fw,fh)=(w as f32*k,h as f32*k);
        assert_eq!(at(&s,480,(270.-fh*0.3) as u32),RED);
        assert_eq!(at(&s,480,(270.+fh*0.3) as u32),BLUE);
        // Colour around it, right up to its edges.
        let (x,y)=(480.-fw*0.5,270.-fh*0.5);
        if x>4.{assert!(at(&s,x as u32-3,200)==[1,2,3,255]&&at(&s,x as u32+3,200)==RED);}
        if y>4.{assert!(at(&s,300,y as u32-3)==[1,2,3,255]&&at(&s,300,y as u32+3)==RED);}
        s.fill=true;
        for (x,y,c) in [(1,1,RED),(958,1,RED),(1,538,BLUE),(958,538,BLUE)]{assert_eq!(at(&s,x,y),c,"{w} {h}");}
    }
    // Seen through where it is transparent.
    let mut s=Still::image(Picture::new(half([0;4],BLUE,96,54)).unwrap());s.color=[1,2,3];
    assert!(at(&s,480,100)==[1,2,3,255]&&at(&s,480,500)==BLUE);
}

/// Files dropped on the window become cases; the project keeps the images by itself.
#[test]
fn image_files_become_cases(){
    let dir=PathBuf::from("target/test-stills");
    std::fs::create_dir_all(&dir).unwrap();
    let (a,b,c)=(dir.join("Le matin.png"),dir.join("Le soir.jpg"),dir.join("texte.png"));
    half(RED,BLUE,2400,1200).save(&a).unwrap();
    image::DynamicImage::ImageRgba8(half(BLUE,RED,300,200)).to_rgb8().save(&b).unwrap();
    std::fs::write(&c,"pas une image").unwrap();
    let mut app=named(2);
    let mut s=Screen::new(&mut app);
    let wait=|app:&mut App,s:&mut Screen|{let t=std::time::Instant::now();while app.coming.is_some()&&t.elapsed().as_secs()<20{std::thread::sleep(std::time::Duration::from_millis(10));s.play(app,vec![]);}};
    app.read_stills(None,1,vec![a.clone(),c,b.clone()]);
    wait(&mut app,&mut s);
    assert_eq!(names(&app),["A","Le matin","Le soir","B"]);
    assert!(app.status.contains("pas pu être lue"),"{}",app.status);
    let pic=|app:&App,i:usize|app.project.panels[i].still.clone().unwrap().picture.unwrap();
    assert_eq!(pic(&app,1).pixels().dimensions(),(1920,960));
    // Changed for another one, from the panel; then everything is undone.
    app.read_stills(Some(1),1,vec![b]);wait(&mut app,&mut s);
    assert!(pic(&app,1)==pic(&app,2)&&names(&app).len()==4);
    app.do_undo();assert!(pic(&app,1)!=pic(&app,2));
    // On a case that had none; those chosen with it get cases of their own, after it.
    app.read_stills(Some(3),4,vec![a.clone(),a.clone()]);wait(&mut app,&mut s);
    assert_eq!(names(&app),["A","Le matin","Le soir","B","Le matin"]);
    assert!(app.sel_panel==3&&pic(&app,3)==pic(&app,4)&&!app.panel().camera.ground_line&&app.panel().still.as_ref().unwrap().color==[255;3]);
    app.do_undo();assert!(names(&app).len()==4&&app.project.panels[3].still.is_none());
    // Shown on the sheet as an image.
    app.select_panel(1);for _ in 0..2{s.play(&mut app,vec![]);}
    let view=app.last_view.expand(1.);
    let shown=|s:&Screen|s.shapes.iter().filter(|(c,x)|view.contains_rect(*c)&&match x{
        egui::Shape::Rect(r)=>r.brush.is_some(),egui::Shape::Mesh(m)=>m.texture_id!=egui::TextureId::default(),_=>false}).count();
    assert_eq!(shown(&s),1);
    // Playing, too; and not on the case that follows.
    app.start_play(&s.ctx.clone(),PlayKind::Film);
    let mut seen=std::collections::BTreeMap::new();
    for _ in 0..170{s.play(&mut app,vec![]);let pb=app.playing.as_ref().unwrap();seen.insert(pb.seq[pb.idx].panel,shown(&s));}
    assert_eq!(seen.into_values().collect::<Vec<_>>(),[0,1,1,0]);
    app.playing=None;
    // Saved and read again without the files.
    let text=serde_json::to_string(&crate::motion::fold(&app.project)).unwrap();
    std::fs::remove_file(&a).unwrap();
    let mut back:Project=serde_json::from_str(&text).unwrap();
    crate::motion::unfold(&mut back).unwrap();
    assert!(back.panels==app.project.panels);
    assert!(pic(&app,1).pixels()==back.panels[1].still.as_ref().unwrap().picture.as_ref().unwrap().pixels());
    let im=film(&app,1,960);
    assert!(im.get_pixel(480,150).0==RED&&im.get_pixel(480,400).0==BLUE&&im.get_pixel(480,10).0==[0,0,0,255]);
    // Cases without a screen are written as before; a damaged image doesn't lose the project.
    assert!(!serde_json::to_string(&Panel::new(1)).unwrap().contains("still"));
    let hurt=r#"{"color":[1,2,3],"picture":"AAAA"}"#;
    assert!(serde_json::from_str::<Still>(hurt).unwrap().picture.is_some());
}
/// A photo is kept light, and comes back nearly the same.
#[test]
fn photos_stay_light(){
    let mut v=7u32;
    let photo=RgbaImage::from_fn(1600,900,|x,y|{v=v.wrapping_mul(1664525).wrapping_add(1013904223);let n=(v>>28) as u8;Rgba([(x/8) as u8+n,(y/5) as u8+n,90+n,255])});
    let p=Picture::new(photo).unwrap();
    let text=serde_json::to_string(&p).unwrap();
    assert!(text.len()<3_000_000,"{}",text.len());
    let back:Picture=serde_json::from_str(&text).unwrap();
    assert!(back==p);
    let far=back.pixels().pixels().zip(p.pixels().pixels()).map(|(a,b)|a.0[0].abs_diff(b.0[0]) as u64).sum::<u64>()/(1600*900);
    assert!(far<8,"{far}");
}
