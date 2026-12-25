//! Looking closer in the views of the workshop: wheel, pinch, the hand and a few buttons.
use super::*;

/// The views that have a look of their own; the two drawings are 0 and 1.
pub(super) const PART:usize=2;
pub(super) const VOLUME:usize=3;
pub(super) const TALKING:usize=4;
const RANGE:[f32;2]=[0.5,12.];
const HELP:&str="Molette : zoomer là où est le pointeur.\nBouton droit ou molette enfoncée, ou Espace + glisser : déplacer la vue.\nTablette : deux doigts.";
const HELP_PAINTING:&str="Molette : zoomer là où est le pointeur.\nMolette enfoncée, ou Espace + glisser : déplacer la vue.\nTablette : deux doigts.";

const MOVE:&str="Bouton droit ou Espace + glisser : déplacer";

/// How close a view is, and how far its middle was moved on the screen.
#[derive(Clone,Copy,PartialEq,Debug)]
pub(super) struct Eye{pub zoom:f32,pub shift:Vec2}
impl Default for Eye{fn default()->Self{Self{zoom:1.,shift:Vec2::ZERO}}}
impl Eye{
    /// Where the origin of a drawing goes, and its scale, from what they are without zoom.
    pub(super) fn seen(self,r:Rect,(off,s):(Pos2,f32))->(Pos2,f32){
        (r.center()+self.shift+(off-r.center())*self.zoom,s*self.zoom)
    }
    /// Closer or farther; what is at this place of the screen stays there.
    pub(super) fn closer(&mut self,r:Rect,at:Pos2,k:f32){
        let zoom=(self.zoom*k).clamp(RANGE[0],RANGE[1]);
        let d=at-r.center();
        self.shift=d-(d-self.shift)*(zoom/self.zoom);
        self.zoom=zoom;
        self.hold(r);
    }
    /// The drawing cannot be lost outside the view.
    fn hold(&mut self,r:Rect){
        let m=r.size()*0.5*self.zoom;
        self.shift=Vec2::new(self.shift.x.clamp(-m.x,m.x),self.shift.y.clamp(-m.y,m.y));
    }
}

#[derive(Default)]
pub(super) struct Eyes{
    pub at:[Eye;5],
    /// The view being moved.
    pan:Option<egui::Id>,
    pinch:Option<egui::Id>,
    /// Steps to undo when the button went down.
    steps:usize,
}
/// What the hand asks for in one image.
struct Ask{by:Vec2,zoom:f32,at:Pos2}

pub(super) enum Press{By(f32),Fit}

impl SketchPad{
    /// Reads the gestures that move the view. The tools get an answer without any button in it
    /// while the view is held.
    fn gesture(&mut self,ui:&Ui,resp:&Response,r:Rect,right:bool,wheel:bool)->(Response,Ask){
        use egui::PointerButton::{Middle,Secondary};
        let (multi,touching,space,pressed,middle,second)=ui.input(|i|
            (i.multi_touch(),i.any_touches(),i.key_down(Key::Space),i.pointer.any_pressed(),i.pointer.button_down(Middle),i.pointer.button_down(Secondary)));
        let space=space&&!ui.ctx().egui_wants_keyboard_input();
        let mut ask=Ask{by:Vec2::ZERO,zoom:1.,at:r.center()};
        let id=resp.id;
        if pressed&&resp.contains_pointer(){
            if self.undo.len()>=60{self.undo.remove(0);}
            self.eyes.steps=self.undo.len();
        }
        if let Some(m)=multi.filter(|m|m.num_touches>=2&&(self.eyes.pinch==Some(id)||self.eyes.pinch.is_none()&&r.contains(m.start_pos))){
            if self.eyes.pinch.is_none(){
                // The first finger had begun to draw.
                if self.undo.len()>self.eyes.steps{if let Some(d)=self.undo.pop(){self.restore(d);}}
                self.grab=None;self.pull=None;self.moving=None;self.live=None;self.cut=None;self.desk.release();
                self.eyes.pinch=Some(id);
            }
            ask=Ask{by:m.translation_delta,zoom:m.zoom_delta,at:m.center_pos};
            ui.ctx().request_repaint();
        }else if self.eyes.pinch==Some(id)&&!touching{self.eyes.pinch=None;}
        else if self.eyes.pinch.is_none()&&resp.contains_pointer(){
            let (pinch,turn)=ui.input(|i|(i.zoom_delta(),i.smooth_scroll_delta().y));
            ask.zoom=pinch*if wheel{(turn*0.0035).exp()}else{1.};
            if let Some(p)=ui.input(|i|i.pointer.hover_pos()){ask.at=p;}
        }
        if resp.drag_started()&&(space||middle||right&&second){self.eyes.pan=Some(id);}
        let pan=self.eyes.pan==Some(id);
        if pan{
            if resp.dragged(){ask.by+=resp.drag_delta();}
            if !resp.dragged()||resp.drag_stopped(){self.eyes.pan=None;}
        }
        let hand=space&&!resp.dragged()&&resp.contains_pointer();
        if !(pan||hand||self.eyes.pinch==Some(id)){return (resp.clone(),ask)}
        (ui.interact(r,id.with("held"),Sense::hover()).on_hover_cursor(egui::CursorIcon::Grab),ask)
    }
    /// The gestures of one view. `right`: its right button moves it.
    pub(super) fn look(&mut self,ui:&Ui,resp:Response,r:Rect,which:usize,right:bool)->Response{
        // The wheel sizes the picture that lies under a drawing while it is being placed.
        let wheel=which>PART||self.tool!=REF||self.refs[self.slot()].is_none();
        let (resp,ask)=self.gesture(ui,&resp,r,right,wheel);
        let eye=&mut self.eyes.at[which];
        eye.shift+=ask.by;
        eye.closer(r,ask.at,ask.zoom);
        resp
    }
    /// The same for the sheet of the mouth, which keeps the place it looks at: middle and half height.
    pub(super) fn look_mouth(&mut self,ui:&Ui,resp:Response,r:Rect,mut lens:[f32;3])->(Response,[f32;3]){
        let (resp,ask)=self.gesture(ui,&resp,r,true,true);
        let half=r.height().min(r.width())*0.5;
        let was=lens;
        lens[2]=(lens[2]/ask.zoom).clamp(4.,200.);
        let d=ask.at-r.center();
        for (a,(d,by)) in [(d.x,ask.by.x),(d.y,ask.by.y)].into_iter().enumerate(){
            lens[a]=(lens[a]+d*(was[2]-lens[2])/half-by*lens[2]/half).clamp(-150.,470.);
        }
        if lens!=was{self.desk.lens=Some(lens);}
        (resp,lens)
    }
    /// The buttons of a view, over its corner.
    pub(super) fn eye_bar(&mut self,ui:&mut Ui,r:Rect,which:usize){
        let eye=self.eyes.at[which];
        let help=if which==VOLUME&&self.tool==PAINT{HELP_PAINTING}else{HELP};
        let hint=if which==VOLUME&&self.tool==PAINT{"Molette : zoom · Bouton droit : tourner\nEspace + glisser : déplacer".to_owned()}
            else if which>=VOLUME{format!("Molette : zoom · Glisser : tourner\n{MOVE}")}
            else if self.tool==REF&&self.refs[self.slot()].is_some(){format!("Ctrl + molette : zoom\n{MOVE}")}
            else{format!("Molette : zoom\n{MOVE}")};
        match bar(ui,r,eye.zoom,eye!=Eye::default(),(&hint,help),self.eyes.pan.is_some()){
            Some(Press::By(k))=>self.eyes.at[which].closer(r,r.center(),k),
            Some(Press::Fit)=>self.eyes.at[which]=Eye::default(),
            None=>{}
        }
    }
    pub(super) fn mouth_bar(&mut self,ui:&mut Ui,r:Rect){
        let Some(l)=self.desk.lens else{return};
        match bar(ui,r,160./l[2],true,(&format!("Molette : zoom\n{MOVE}"),HELP),self.eyes.pan.is_some()){
            Some(Press::By(k))=>self.desk.lens=Some([l[0],l[1],(l[2]/k).clamp(4.,200.)]),
            Some(Press::Fit)=>self.desk.lens=None,
            None=>{}
        }
    }
}

/// « − 100 % + Ajuster », at the bottom right of a view, and beside it what the mouse does.
fn bar(ui:&mut Ui,r:Rect,zoom:f32,moved:bool,(hint,help):(&str,&str),moving:bool)->Option<Press>{
    if moving{ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);}
    let (h,w)=(28.,[30.,58.,30.,72.]);
    let all=Rect::from_min_size(r.right_bottom()-Vec2::new(w.iter().sum::<f32>()+12.+12.,h+12.),Vec2::new(w.iter().sum::<f32>()+12.,h));
    let words=ui.painter().layout_job({
        let mut j=egui::text::LayoutJob::simple(hint.to_owned(),egui::FontId::proportional(12.5),TEXT_SOFT,f32::INFINITY);
        j.halign=Align::RIGHT;j
    });
    // Only written: the pointer goes through it.
    let mut end=all.left_center()-Vec2::new(16.,words.size().y*0.5);
    // Above the buttons in a narrow view.
    if end.x-words.size().x<r.left()+8.{end=all.right_top()-Vec2::new(4.,words.size().y+10.);}
    if end.x-words.size().x>r.left(){
        ui.painter().rect_filled(words.rect.translate(end.to_vec2()).expand2(Vec2::new(6.,2.)),5.,Color32::from_white_alpha(215));
        ui.painter().galley(end,words,TEXT_SOFT);
    }
    // Neither the gaps nor a slip of the hand on a button reach the drawing behind.
    ui.interact(all.expand(4.),ui.scope_id().with(("eye",r.left() as i32)),Sense::click_and_drag()).on_hover_text(help);
    ui.painter().rect_filled(all.expand(4.),7.,Color32::from_white_alpha(232));
    ui.painter().rect_stroke(all.expand(4.),7.,egui::Stroke::new(1.,Color32::from_gray(215)),StrokeKind::Inside);
    let mut x=all.left();
    let spots=w.map(|w|{let c=Rect::from_min_size(Pos2::new(x,all.top()),Vec2::new(w,h));x+=w+4.;c});
    let button=|t:&str|egui::Button::new(RichText::new(t).size(15.)).sense(Sense::click_and_drag());
    let mut out=None;
    if ui.put(spots[0],button("−")).on_hover_text("Plus loin").clicked(){out=Some(Press::By(1./1.25));}
    ui.painter().text(spots[1].center(),Align2::CENTER_CENTER,format!("{:.0} %",zoom*100.),egui::FontId::proportional(14.),TEXT_SOFT);
    if ui.put(spots[2],button("+")).on_hover_text("Plus près").clicked(){out=Some(Press::By(1.25));}
    if ui.add_enabled_ui(moved,|ui|ui.put(spots[3],button("Ajuster")).on_hover_text("Revenir à la vue entière")).inner.clicked(){out=Some(Press::Fit);}
    out
}
