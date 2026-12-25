// What is really shown during playback.
use super::motion_tests::{app,painted_rex,Screen};
use super::*;

/// What the sheet shows, words aside.
fn sheet(app:&App,s:&Screen)->String{
    let r=app.last_view.expand(1.);
    s.shapes.iter().filter(|(c,x)|r.contains_rect(*c)&&!matches!(x,egui::Shape::Text(_))).map(|(_,x)|format!("{x:?}")).collect()
}
/// Poses placed image by image are seen when playing, from both steps.
#[test]
fn animated_images_are_played_from_the_storyboard_too(){
    let rex=painted_rex();
    let mut app=app(vec![vec![rex.clone()],vec![rex]]);
    app.mode=Mode::Animation;
    for _ in 0..4{app.add_frame(false);}
    let sketch=app.panel().sketch.clone();
    for (k,f) in app.project.panels[0].frames.iter_mut().enumerate(){
        f.drawing=sketch.clone();
        f.drawing.objects[0].set_joint(2,[0.,0.,0.15*(k+1) as f32]);
    }
    app.project.fps=20;app.project.panels[0].duration=0.5;app.project.panels[1].duration=0.5;
    // The planned length is kept: the last image stays; longer animations aren't cut.
    let frames=|app:&App|app.project.animatic_sequence().iter().map(|s|(s.panel,s.frame)).collect::<Vec<_>>();
    let mut want:Vec<_>=(0..10usize).map(|k|(0,Some(k.min(3)))).collect();want.extend([(1,None);10]);
    assert_eq!(frames(&app),want);
    app.project.panels[0].duration=0.1;
    assert_eq!(frames(&app).iter().filter(|f|f.0==0).count(),4);
    app.project.panels[0].duration=0.5;
    for mode in [Mode::Storyboard,Mode::Animation]{
        app.playing=None;app.mode=mode;app.sel_panel=0;app.sel_frame=0;
        let mut s=Screen::new(&mut app);
        s.click(&mut app,"▶ Lecture");
        let mut seen=std::collections::BTreeMap::new();
        for _ in 0..24{
            s.play(&mut app,vec![]);
            let pb=app.playing.as_ref().unwrap();
            if let Some(f)=pb.seq[pb.idx].frame{seen.insert(f,sheet(&app,&s));}
        }
        let mut pictures:Vec<_>=seen.values().collect();pictures.dedup();
        assert_eq!((seen.len(),pictures.len()),(4,4));
    }
}
