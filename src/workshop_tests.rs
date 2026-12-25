// Checks of the object workshop: samples, profile first, pictures and patterns.
use super::*;
use super::motion_tests::Screen;

fn shelf()->std::sync::MutexGuard<'static,()>{crate::library::SHELF.lock().unwrap_or_else(|e|e.into_inner())}
/// Removes what an earlier run of this check has left in the folder of the checks.
fn forget(name:&str){
    let (dir,id)=(crate::library::dir(),crate::library::reference_id(name));
    assert!(dir.starts_with(concat!(env!("CARGO_MANIFEST_DIR"),"/target/test-home")));
    for f in [dir.join(format!("{id}.gltf")),dir.join(format!("{id}.ancien")),dir.join(format!("References/{id}.json")),
        dir.join(format!("References/{id}-0.png")),dir.join(format!("References/{id}-1.png"))]{let _=std::fs::remove_file(f);}
}
fn app()->App{App::with(Project::empty(),String::new(),None,false)}
fn at(s:&Screen,text:&str)->Option<Pos2>{s.texts.iter().find(|t|t.0==text).map(|t|t.1.center())}
/// The page of the workshop on the screen: place of a point, and scale.
fn page(s:&Screen)->(Pos2,f32){
    // The sheet is the widest white rectangle.
    let r=s.shapes.iter().filter_map(|(_,x)|if let egui::Shape::Rect(r)=x{(r.fill==Color32::WHITE).then_some(r.rect)}else{None})
        .max_by(|a,b|a.area().total_cmp(&b.area())).unwrap();
    let k=(r.height()-20.)/320.;
    (r.center()-Vec2::new(150.,160.)*k,k)
}

#[test]
fn a_sample_becomes_an_object_with_a_name(){
    let _shelf=shelf();
    forget("Mon rex à moi");crate::library::reload();
    let mut app=app();
    app.tool=Tool::Object;
    let mut s=Screen::new(&mut app);
    let rex="Chat";
    // The samples are not on the main screen.
    assert!(at(&s,rex).is_none(),"a sample is on the main screen");
    s.click(&mut app,"Atelier d'objets");
    let card=at(&s,rex).expect("the sample in the workshop")-Vec2::new(0.,60.);
    s.drag(&mut app,card,Vec2::ZERO);
    assert!(at(&s,"Donnez un nom à votre objet").is_some());
    // Typing replaces the suggested name.
    s.play(&mut app,vec![egui::Event::Text("Mon rex à moi".into())]);
    s.play(&mut app,vec![]);
    s.click(&mut app,"Créer l’objet");
    let pad=app.pad.as_ref().unwrap();
    assert_eq!((pad.name.as_str(),pad.tab,pad.mouth.is_some()),("Mon rex à moi",0,true),"{}",pad.message);
    assert!(pad.message.starts_with('«'),"{}",pad.message);
    assert!(crate::library::own().iter().any(|t|t.name=="Mon rex à moi"));
    s.click(&mut app,"Fermer");
    assert!(app.pad.is_none()&&at(&s,"Mon rex à moi").is_some(),"it is on the main screen");
    // The same name cannot be given twice.
    s.click(&mut app,"Atelier d'objets");
    let card=at(&s,rex).unwrap()-Vec2::new(0.,60.);
    s.drag(&mut app,card,Vec2::ZERO);
    s.play(&mut app,vec![egui::Event::Text("Mon rex à moi".into())]);
    s.play(&mut app,vec![]);
    assert!(at(&s,"Un de vos objets porte déjà ce nom.").is_some());
    s.click(&mut app,"Créer l’objet");
    assert!(app.pad.as_ref().unwrap().naming.is_some());
    s.click(&mut app,"Annuler");
    assert!(app.pad.as_ref().unwrap().naming.is_none()&&app.pad.as_ref().unwrap().tab==GALLERY);
    forget("Mon rex à moi");crate::library::reload();
}

#[test]
fn the_profile_can_come_first(){
    let _shelf=shelf();
    let mut app=app();
    let mut s=Screen::new(&mut app);
    app.pad=Some(SketchPad::blank());
    app.pad.as_mut().unwrap().tab=GALLERY;
    s.play(&mut app,vec![]);s.play(&mut app,vec![]);
    let card=at(&s,"Feuille blanche : profil").unwrap()-Vec2::new(0.,60.);
    s.drag(&mut app,card,Vec2::ZERO);
    assert!(at(&s,"1   Profil").is_some()&&at(&s,"2   Face facultative").is_some());
    let [side,front]=crate::profile_tests::dog();
    let pad=app.pad.as_mut().unwrap();
    pad.views[0]=side.clone();
    s.click(&mut app,"Quadrupède");
    let pad=app.pad.as_mut().unwrap();
    // The skeleton of the menu, its tail along the one that is drawn.
    let menu=crate::anatomy::Anatomy::profile(2);
    assert!(pad.anatomy.kind==2&&pad.anatomy.points[..21]==menu.points[..21]&&pad.anatomy.points.len()==menu.points.len());
    assert_eq!(pad.once(),[true;2],"each leg was drawn once");
    // The volume has both eyes and four legs.
    s.click(&mut app,"Calculer la 3D");
    let o=app.pad.as_ref().unwrap().preview.clone().expect("a volume");
    let solid=crate::solid::build(&o).unwrap();
    assert_eq!(solid.parts.len(),11);
    for i in 0..3{assert!((o.anatomy.points[4+i][0]-o.anatomy.points[7+i][0]).abs()<1e-4);}
    // A front view makes it wider.
    let wide=|o:&Object3D|crate::solid::build(o).unwrap().parts[0].verts.iter().map(|p|p[2]).fold(0.,f32::max);
    let pad=app.pad.as_mut().unwrap();
    pad.tab=1;pad.views[1]=front.clone();
    pad.generate();
    assert!(wide(pad.preview.as_ref().unwrap())!=wide(&o));
    // Both flat views are laid the right way round: nothing is mirrored.
    for tab in 0..2{pad.tab=tab;let m=pad.flat().unwrap().1;assert!(m[0]>0.&&m[2]>0.,"{tab} {m:?}");}
    // Turning the main drawing into the face swaps the two views; undo brings it all back.
    pad.tab=0;
    s.play(&mut app,vec![]);
    s.click(&mut app,"Face");
    let pad=app.pad.as_mut().unwrap();
    assert!(pad.side.is_none()&&pad.views==[front.clone(),side.clone()]&&pad.anatomy.kind==0);
    pad.undo_step(false);
    assert!(pad.side.is_some()&&pad.views==[side,front]&&pad.anatomy.kind==2);
    // The tail can be asked for on both sides.
    pad.tab=0;pad.tool=MODIFY;pad.picked=Some(4);
    s.play(&mut app,vec![]);
    s.click(&mut app,"Des deux côtés");
    let pad=app.pad.as_mut().unwrap();
    let o=pad.object().unwrap();
    assert_eq!(crate::solid::build(&o).unwrap().parts.len(),12);
    // Old four-legged sketches open as profiles.
    let mut old=crate::sketch::fit(&crate::anatomy::quadruped()).unwrap();
    old.anatomy=crate::anatomy::Anatomy::preset(2).normalized(&crate::anatomy::quadruped());
    let mut pad=SketchPad::blank();
    assert!(pad.open(&old,None)&&pad.side.is_some()&&pad.sideways());
    assert_eq!(pad.once(),[false;2],"its four legs are all drawn");
}

/// A picture with a chequered coat, as a photo would be.
fn photo()->image::RgbaImage{
    image::RgbaImage::from_fn(400,300,|x,y|{
        let k=((x/20+y/20)%2) as u8;
        image::Rgba([200-90*k,140-60*k,60+((x/8)%2) as u8*20,255])
    })
}

#[test]
fn a_picture_lies_under_the_drawing_and_gives_patterns(){
    use crate::paint::FILL;
    let _shelf=shelf();
    let name="Bête à carreaux";
    forget(name);
    let file=std::env::temp_dir().join(format!("croquade-photo-{}.png",std::process::id()));
    photo().save(&file).unwrap();
    let mut app=app();
    let mut s=Screen::new(&mut app);
    let mut pad=SketchPad::blank();
    pad.start([crate::profile_tests::dog()[0].clone(),vec![]],2,true);
    pad.read_image(&s.ctx,file.clone());
    app.pad=Some(pad);
    for _ in 0..300{
        s.play(&mut app,vec![]);
        if !app.pad.as_ref().unwrap().waiting(){break}
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    s.play(&mut app,vec![]);
    let _=std::fs::remove_file(&file);
    let r=app.pad.as_ref().unwrap().refs[0].clone().expect("the picture");
    assert_eq!((r.img.width(),r.mid),(400,[150.,160.]));
    let image=|s:&Screen|s.shapes.iter().any(|(_,x)|matches!(x,egui::Shape::Rect(r) if r.brush.is_some())||matches!(x,egui::Shape::Mesh(m) if m.texture_id!=egui::TextureId::default()));
    assert!(image(&s),"it is on the sheet");
    // It moves with the pointer.
    s.click(&mut app,"Placer l’image");
    let (o,k)=page(&s);
    s.drag(&mut app,o+Vec2::new(150.,160.)*k,Vec2::new(12.,-8.)*k);
    let m=app.pad.as_ref().unwrap().refs[0].as_ref().unwrap().mid;
    assert!((m[0]-162.).abs()<0.3&&(m[1]-152.).abs()<0.3,"{m:?}");
    // A frame drawn on it becomes a pattern, laid on the body by a click.
    s.click(&mut app,"Prélever une texture");
    let (o,k)=page(&s);
    s.drag(&mut app,o+Vec2::new(100.,110.)*k,Vec2::new(84.,56.)*k);
    let pad=app.pad.as_ref().unwrap();
    assert_eq!((pad.paint.textures.len(),pad.motif,pad.tool,pad.pen),(1,Some(0),PAINT,FILL),"{}",pad.message);
    let t=&pad.paint.textures[0];
    assert!(t.valid()&&t.w==96&&t.h==64,"{} {}",t.w,t.h);
    s.drag(&mut app,o+Vec2::new(140.,150.)*k,Vec2::ZERO);
    let pad=app.pad.as_mut().unwrap();
    assert_eq!(pad.paint.fills.len(),1);
    assert_eq!(pad.paint.fills[0].texture,Some(0));
    // On the sheet, each square of the coat is where it was on the picture.
    let (model,map)=pad.flat().unwrap();
    let view=crate::paint::view(&model,&FLAT).unwrap();
    let squares:Vec<Stroke>=view.render(&pad.paint).into_iter().filter(|s|s.width==0.).collect();
    assert!(squares.len()>300,"{}",squares.len());
    let refs=pad.refs[0].clone().unwrap();
    let f=refs.frame();
    let (mut good,mut all)=(0,0);
    for q in &squares{
        let c=[(q.pts[0][0]+q.pts[2][0])*0.5*map[0]+map[1],(q.pts[0][1]+q.pts[2][1])*0.5*map[2]+map[3]];
        if c[0]<102.||c[0]>182.||c[1]<112.||c[1]>164.{continue}
        let p=refs.img.get_pixel((((c[0]-f[0])/refs.width)*400.) as u32,(((c[1]-f[1])/(f[3]-f[1]))*300.) as u32);
        all+=1;
        if (p.0[0] as i32-q.color[0] as i32).abs()<46{good+=1;}
    }
    assert!(all>80&&good*10>all*8,"{good} of {all}");
    // Changing the outline moves the measure of the model, not the pattern on the page.
    let before=pad.paint.textures[0].clone();
    let old=pad.frame.unwrap();
    pad.views[0].push(vec![[150.,20.],[160.,20.],[160.,30.],[150.,30.],[150.,20.]]);
    pad.object().unwrap();
    let (new,t)=(pad.frame.unwrap(),pad.paint.textures[0].clone());
    assert!(new!=old&&(old[0]+before.at[0]*old[2]-new[0]-t.at[0]*new[2]).abs()<0.01&&(before.size*old[2]-t.size*new[2]).abs()<0.01);
    pad.views[0].pop();
    // Kept with the model, pattern and picture come back.
    pad.name=name.into();pad.save();
    assert!(pad.message.starts_with('«'),"{}",pad.message);
    let copy=Object3D::new(obj3d::find(&crate::library::reference_id(name)).unwrap(),[480.,270.],[40,43,56,255]);
    let mut again=SketchPad::blank();
    assert!(again.open(&copy,None));
    again.find_images(&s.ctx);
    assert!(again.paint.textures.len()==1&&again.paint.fills[0].texture==Some(0)&&again.side.is_some());
    let r=again.refs[0].as_ref().unwrap();
    assert!(r.img.as_raw()==refs.img.as_raw()&&(r.mid[0]-refs.mid[0]).abs()<1e-3&&again.refs[1].is_none());
    // Seen from several sides, with the pattern following the legs.
    let mut sheet=image::RgbaImage::from_pixel(1440,460,image::Rgba([255;4]));
    let mut o=copy;
    o.size=46.;
    for piece in [1u32,5,6]{o.paint.fill(crate::paint::LINE+piece,None,Some(o.paint.textures[0].mean()),Some(0));}
    for (i,yaw) in [0.,0.7,1.5].into_iter().enumerate(){
        o.rot=[yaw,0.,0.];
        if i>0{o.set_joint(4,[0.,0.,0.5]);}
        let d=Drawing{strokes:vec![],objects:vec![o.clone()]};
        let tile=crate::export::render_image(&d,&obj3d::Camera::default(),960);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,240,40,480,460).to_image(),i as i64*480,0);
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/textures.png").unwrap();
    // Taking the picture off and saving again leaves nothing behind.
    again.refs[0]=None;again.save();
    assert!(!crate::library::dir().join(format!("References/{}-0.png",crate::library::reference_id(name))).exists());
    // Removing the pattern takes it off the model.
    again.paint.drop_texture(0);
    assert!(again.paint.is_blank());
    forget(name);crate::library::reload();
}

/// The animals of the library show the same face on both flanks.
#[test]
fn library_animals_have_both_eyes(){
    let mut sheet=image::RgbaImage::from_pixel(1440,920,image::Rgba([255;4]));
    for (row,id) in ["trex","triceratops"].into_iter().enumerate(){
        let mut pad=SketchPad::blank();
        assert!(pad.open(&Object3D::new(obj3d::find(id).unwrap(),[480.,270.],[40,43,56,255]),None));
        let mut o=pad.object().unwrap();
        for (i,yaw) in [0.4,1.5,2.6].into_iter().enumerate(){
            o.rot=[yaw,0.,0.];
            let d=Drawing{strokes:vec![],objects:vec![o.clone()]};
            let tile=crate::export::render_image(&d,&obj3d::Camera::default(),960);
            image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,240,40,480,460).to_image(),i as i64*480,row as i64*460);
        }
        let solid=crate::solid::build(&o).unwrap();
        let flank=|sign:f32|solid.details.iter().filter(|l|l.iter().all(|p|p.0[2]*sign>0.)).count();
        eprintln!("{id}: {} near, {} far",flank(-1.),flank(1.));
        assert!(flank(-1.)>0&&flank(-1.)==flank(1.),"{id}");
    }
    sheet.save("shots/animals.png").unwrap();
}

/// An animal from a blank page, with the pointer: the skeleton guides, the other legs come alone.
#[test]
fn an_animal_is_drawn_around_its_skeleton(){
    let _shelf=shelf();
    let mut app=app();
    let mut s=Screen::new(&mut app);
    app.pad=Some(SketchPad::blank());
    app.pad.as_mut().unwrap().tab=GALLERY;
    for _ in 0..2{s.play(&mut app,vec![]);}
    let card=at(&s,"Feuille blanche : profil").unwrap()-Vec2::new(0.,60.);
    s.drag(&mut app,card,Vec2::ZERO);
    s.click(&mut app,"Quadrupède");
    // The white middles of the joints: only the near legs, whatever the tool.
    let joints=|s:&Screen|s.shapes.iter().filter(|(_,x)|matches!(x,egui::Shape::Circle(c) if c.fill==Color32::WHITE&&c.radius==4.)).count();
    {let p=app.pad.as_ref().unwrap();assert!(p.tab==0&&p.anatomy.kind==2&&p.side.is_some(),"tab {} kind {}",p.tab,p.anatomy.kind);}
    assert_eq!(joints(&s),17);
    s.click(&mut app,"Feutre");
    assert_eq!(joints(&s),17,"the skeleton stays with a brush in hand");
    assert!(s.texts.iter().any(|t|t.0.starts_with("Les brosses colorient")));
    // Traced in a single gesture around it, in a window of ordinary shape.
    s.click(&mut app,"Contour");
    s.size=Vec2::new(1900.,1400.);
    for _ in 0..2{s.play(&mut app,vec![]);}
    let (o,k)=page(&s);
    let line:Vec<Pos2>=crate::profile_tests::traced()[0].iter().map(|p|o+Vec2::new(p[0],p[1])*k).collect();
    let press=|pos:Pos2,pressed:bool|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
    s.play(&mut app,vec![egui::Event::PointerMoved(line[0])]);
    s.play(&mut app,vec![press(line[0],true)]);
    for p in &line[1..]{s.play(&mut app,vec![egui::Event::PointerMoved(*p)]);}
    s.play(&mut app,vec![press(*line.last().unwrap(),false)]);
    for _ in 0..2{s.play(&mut app,vec![]);}
    // The other flank already shows on the sheet.
    assert!(at(&s,"En gris : l’autre flanc, ajouté par symétrie.").is_some());
    assert!(!app.pad.as_ref().unwrap().twins.is_empty());
    s.click(&mut app,"Calculer la 3D");
    let o=app.pad.as_ref().unwrap().preview.clone().unwrap();
    assert_eq!(crate::solid::build(&o).unwrap().parts.len(),5);
    // Its body and its legs are one shape for the brushes.
    let pad=app.pad.as_mut().unwrap();
    pad.tab=0;
    let (flat,_)=pad.flat().unwrap();
    assert!(crate::paint::view(&flat,&FLAT).unwrap().hit([480.,270.]).is_some());
}

/// An object goes after a question, comes back if asked, and films keep it.
#[test]
fn an_object_is_removed_and_put_back(){
    let _shelf=shelf();
    let name="Objet à jeter";
    let away=crate::library::removed_dir();
    assert!(away.starts_with(concat!(env!("CARGO_MANIFEST_DIR"),"/target/test-home")));
    let id=crate::library::reference_id(name);
    let clean=||{forget(name);for e in ["","  (2)"," (2)"]{let _=std::fs::remove_file(away.join(format!("{id}{e}.gltf")));}for e in [".json","-0.png","-1.png"]{let _=std::fs::remove_file(away.join(format!("References/{id}{e}")));}};
    clean();
    let make=||{let mut p=SketchPad::blank();p.start([crate::anatomy::quadruped(),vec![]],2,true);p.name=name.into();p.save();assert!(p.message.contains("ajouté"),"{}",p.message);};
    make();
    // Its reference picture goes with it.
    let refs=crate::library::dir().join("References");std::fs::create_dir_all(&refs).unwrap();
    std::fs::write(refs.join(format!("{id}.json")),"[null,null]").unwrap();
    let own=||crate::library::own().iter().any(|t|t.name==name);
    let film=Object3D::new(obj3d::find(&id).unwrap(),[480.,270.],[0,0,0,255]);
    let mut app=app();
    app.pad=Some(SketchPad::blank());app.pad.as_mut().unwrap().tab=GALLERY;
    let mut s=Screen::new(&mut app);
    s.size=Vec2::new(1500.,1600.);s.play(&mut app,vec![]);
    // The bin beside its name.
    let bin=|s:&Screen|{let n=at(s,name).unwrap();s.texts.iter().filter(|t|t.0=="🗑").map(|t|t.1.center()).filter(|p|(p.y-n.y).abs()<12.&&p.x<n.x).max_by(|a,b|a.x.total_cmp(&b.x)).unwrap()};
    let p=bin(&s);s.drag(&mut app,p,Vec2::ZERO);
    s.click(&mut app,"Garder");
    assert!(own());
    let p=bin(&s);s.drag(&mut app,p,Vec2::ZERO);
    s.click(&mut app,"Supprimer l’objet");
    s.play(&mut app,vec![]);
    assert!(!own()&&!crate::library::reference_exists(name)&&!refs.join(format!("{id}.json")).exists());
    assert!(at(&s,name).is_none());
    // The film still draws it, whether it was redrawn or only posed.
    assert!(film.template().is_some()&&!obj3d::strokes(std::slice::from_ref(&film),&obj3d::Camera::default()).is_empty());
    assert!(obj3d::find(&id).is_some()&&!obj3d::categories().contains(&obj3d::REMOVED));
    s.click(&mut app,"Rétablir");
    assert!(own()&&refs.join(format!("{id}.json")).exists());
    // Another of the same name: the one removed waits, both files are kept.
    let t=crate::library::own().into_iter().find(|t|t.name==name).unwrap();
    let first=crate::library::remove(t).unwrap();
    make();
    assert!(own()&&crate::library::restore(&first).is_err());
    let t=crate::library::own().into_iter().find(|t|t.name==name).unwrap();
    crate::library::remove(t).unwrap();
    assert!(!own()&&away.join(format!("{id}.gltf")).exists()&&away.join(format!("{id} (2).gltf")).exists());
    assert!(crate::library::remove(obj3d::find("chat").unwrap()).is_err(),"samples stay");
    // The same bin beside the drawing.
    make();
    app.pad=None;app.tool=Tool::Object;
    s.play(&mut app,vec![]);s.play(&mut app,vec![]);
    let n=at(&s,name).expect("in the list");
    let p=s.texts.iter().filter(|t|t.0=="🗑"&&(t.1.center()-n).length()<60.&&t.1.center().y<n.y).map(|t|t.1.center()).next().expect("a bin");
    s.drag(&mut app,p,Vec2::ZERO);
    s.click(&mut app,"Supprimer l’objet");
    assert!(!own());
    clean();crate::library::reload();
}
