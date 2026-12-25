//! Fingers, toes and claws: bones added in one go at the end of a limb, with a thumb if asked,
//! that all fold together.
use super::*;
use crate::anatomy::{far,slot,Anatomy,Bone,MOST};
use crate::obj3d::{add,cross,dot,euler,len,mul,normalize,rot_axis,to_euler,V3};

/// How far each joint turns in a closed hand.
const CLOSED:f32=1.35;

/// What is asked for one extremity.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct Digits{
    pub fingers:usize,
    /// Bones in each finger.
    pub bones:usize,
    pub thumb:bool,
    /// The thumb, and the side toward which the fingers fold, on the other side.
    pub other:bool,
}
impl Default for Digits{fn default()->Self{Self{fingers:4,bones:2,thumb:false,other:false}}}
impl Digits{
    /// A thumb never has more than two.
    fn thumb_bones(&self)->usize{if self.thumb{self.bones.min(2)}else{0}}
    pub fn count(&self)->usize{self.fingers*self.bones+self.thumb_bones()}
}

/// The direction of a bone on the page, heights counted upwards.
fn along([u,v]:[[f32;2];2])->V3{normalize([v[0]-u[0],u[1]-v[1],0.])}

impl Anatomy{
    /// The bone that carries the fingers when this one is a finger; else itself.
    pub fn hand(&self,mut bone:usize)->usize{
        while self.bones[bone].fold.is_some()&&bone>0{bone=self.bones[bone].on;}
        bone
    }
    /// The fingers of a bone, each from the hand to its tip.
    pub fn digits(&self,hand:usize)->Vec<Vec<usize>>{
        let next=|on:usize|(on+1..self.bones.len()).filter(move |&i|self.bones[i].on==on&&self.bones[i].fold.is_some());
        next(hand).map(|b|{let mut v=vec![b];while let Some(n)=next(v[v.len()-1]).next(){v.push(n);}v}).collect()
    }
    /// The bones that carry fingers.
    pub fn hands(&self)->Vec<usize>{
        if !self.free(){return vec![]}
        (0..self.bones.len()).filter(|&b|self.bones[b].fold.is_none()&&self.bones.iter().any(|d|d.on==b&&d.fold.is_some())).collect()
    }
    /// Nothing but fingers hangs from this bone.
    pub fn extremity(&self,bone:usize)->bool{
        !self.bones.iter().enumerate().any(|(i,b)|i!=bone&&b.on==bone&&b.fold.is_none())
    }
    pub fn drop_digits(&mut self,hand:usize){
        while let Some(b)=(hand+1..self.bones.len()).find(|&i|self.bones[i].on==hand&&self.bones[i].fold.is_some()){self.cut(b);}
    }
    /// Adds the fingers at the end of a bone, in place of those it had. From its side, they fold
    /// in the page, toward the thumb; from the front, toward the palm.
    pub(super) fn set_digits(&mut self,hand:usize,want:&Digits,side:bool,middle:f32)->bool{
        if hand>=self.bones.len()||!self.extremity(hand){return false}
        let had:usize=self.digits(hand).iter().map(Vec::len).sum();
        if self.bones.len()-had+want.count()>MOST{return false}
        self.drop_digits(hand);
        let ends=self.ends(hand);
        let (d,root)=(along(ends),ends[1]);
        // The thumb: under or behind from the side, toward the body from the front.
        let mut lat=[d[1],-d[0],0.];
        if !side&&lat[0]*(middle-root[0])<0.{lat=mul(lat,-1.);}
        if want.other{lat=mul(lat,-1.);}
        // The palm looks at the viewer or away, as on a real left or right hand.
        let off=root[0]-middle;
        let palm=[0.,0.,if want.thumb&&!side&&off.abs()>4.&&(d[0]*lat[1]-d[1]*lat[0])*off<0.{1.}else{-1.}];
        let step=if want.fingers>1{24f32.min(150./(want.fingers-1) as f32)}else{0.}.to_radians();
        let half=step*(want.fingers-1) as f32*0.5;
        // In the page, however long the limb is.
        let mut long=(crate::solid::dist(ends[0],ends[1])*1.35).clamp(20.,46.);
        let turned=|a:f32|add(mul(d,a.cos()),mul(lat,a.sin()));
        let fan:Vec<(V3,f32,usize,bool)>=(0..want.fingers).map(|k|(turned(half-step*k as f32),[1.,0.92][(k==0||k+1==want.fingers) as usize],want.bones,false))
            .chain(want.thumb.then(||(turned((half+0.65).min(2.2)),0.72,want.thumb_bones(),true))).collect();
        let reach=|q:V3,l:f32|[root[0]+q[0]*l,root[1]-q[1]*l];
        for _ in 0..12{
            if fan.iter().all(|f|{let p=reach(f.0,long*f.1);(6. ..=294.).contains(&p[0])&&(6. ..=314.).contains(&p[1])}){break}
            long*=0.88;
        }
        let name:String=self.bones[hand].name.chars().take(18).collect();
        let (both,start)=(self.bones[hand].both,self.bones[hand].to);
        for (k,(q,share,count,thumb)) in fan.into_iter().enumerate(){
            // Around which line it folds: the thumb goes to meet the others.
            let axis=match (side,thumb){
                (true,false)=>cross(d,lat),
                (true,true)=>mul(cross(lat,d),0.32),
                (false,false)=>cross(q,palm),
                (false,true)=>mul(normalize(cross(q,add(mul(palm,0.8),mul(lat,-0.6)))),0.8),
            };
            let fold=[dot(axis,q),dot(axis,[-q[1],q[0],0.]),axis[2]];
            let (mut from,mut on)=(start,hand);
            for b in 0..count{
                self.points.push(reach(q,long*share*(b+1) as f32/count as f32));
                let label=if thumb{"pouce".to_owned()}else{format!("doigt {}",k+1)};
                self.bones.push(Bone{name:format!("{name} · {label}{}",if count>1{format!(".{}",b+1)}else{String::new()}),from,to:self.points.len()-1,on,both,fold:Some(fold)});
                from=self.points.len()-1;on=self.bones.len()-1;
            }
        }
        true
    }
    /// Around which line a finger bone folds, in space, and how much of the closed hand it takes.
    /// The points of a finished model count their heights upwards.
    fn folding(&self,bone:usize,flank:usize)->Option<(V3,f32)>{
        let f=self.bones[bone].fold?;
        let [u,v]=self.ends(bone);
        let e=normalize([v[0]-u[0],v[1]-u[1],0.]);
        let a=add(add(mul(e,f[0]),mul([-e[1],e[0],0.],f[1])),[0.,0.,f[2]]);
        // The other flank is seen in a mirror.
        let a=if flank==1{[-a[0],-a[1],a[2]]}else{a};
        (len(a)>1e-3).then(||(normalize(a),len(a)*CLOSED))
    }
}
fn joint_of(bone:usize,flank:usize)->usize{if flank==1{far(bone)}else{slot(bone)}}
/// How far the fingers of a hand are folded: 0 straight, 1 closed.
pub(super) fn folded(o:&Object3D,hand:usize,flank:usize)->f32{
    let Some(b)=o.anatomy.digits(hand).first().map(|d|d[0]) else{return 0.};
    let Some((axis,most))=o.anatomy.folding(b,flank) else{return 0.};
    let m=euler(o.joint(joint_of(b,flank)));
    let sin=0.5*dot(axis,[m[2][1]-m[1][2],m[0][2]-m[2][0],m[1][0]-m[0][1]]);
    let v=sin.atan2((m[0][0]+m[1][1]+m[2][2]-1.)*0.5)/most;
    if v.abs()<1e-3{0.}else{v}
}
/// Folds all the fingers of a hand, the thumb against them.
pub(super) fn fold(o:&mut Object3D,hand:usize,flank:usize,much:f32){
    for b in o.anatomy.digits(hand).into_iter().flatten(){
        let Some((axis,most))=o.anatomy.folding(b,flank) else{continue};
        o.set_joint(joint_of(b,flank),to_euler(&rot_axis(axis,most*much)));
    }
}
/// One slider for each hand of a model.
fn sliders(ui:&mut Ui,o:&mut Object3D){
    for h in o.anatomy.hands(){for flank in 0..if o.anatomy.bones[h].both{2}else{1}{
        let mut name=o.anatomy.bones[h].name.clone();
        if o.anatomy.bones[h].both{name+=[" (près)"," (loin)"][flank];}
        ui.push_id(("hand",h,flank),|ui|{
            ui.label(name);
            ui.spacing_mut().slider_width=72.;
            let old=folded(o,h,flank);
            let mut v=old;
            ui.add(egui::Slider::new(&mut v,-0.2..=1.).text("Plier").custom_formatter(|v,_|format!("{:.0} %",v*100.+0.)))
                .on_hover_text("Tous les doigts se plient ensemble, le pouce à l’opposé des autres");
            if v!=old{fold(o,h,flank,v);}
        });
    }}
}
/// The hands of a model placed in a case.
pub(super) fn hands_of(ui:&mut Ui,o:&mut Object3D){
    if o.link.is_some()||o.anatomy.hands().is_empty(){return}
    ui.separator();
    ui.strong("Doigts");
    sliders(ui,o);
    ui.separator();
}
/// The same on the volume of the workshop, only to try them out.
pub(super) fn try_hands(ui:&mut Ui,pad:&mut SketchPad){
    let Some(mut o)=pad.preview.clone().filter(|o|o.link.is_none()&&!o.anatomy.hands().is_empty()) else{return};
    ui.strong("Doigts");
    o.joints=pad.trial.clone();
    sliders(ui,&mut o);
    pad.trial=o.joints;
    ui.small("Essai uniquement : la pose se choisit ensuite dans chaque case.");
}
/// The settings, for the bone that is chosen.
pub(super) fn panel(ui:&mut Ui,pad:&mut SketchPad,bone:usize){
    let hand=pad.anatomy.hand(bone);
    if !pad.anatomy.extremity(hand){return}
    let had=!pad.anatomy.digits(hand).is_empty();
    ui.add_space(4.);
    ui.separator();
    ui.strong("Doigts à l’extrémité");
    if hand!=bone{ui.small(format!("Au bout de « {} ».",pad.anatomy.bones[hand].name));}
    ui.spacing_mut().slider_width=80.;
    let d=&mut pad.digits;
    ui.add(egui::Slider::new(&mut d.fingers,1..=8).text("Doigts"));
    ui.add(egui::Slider::new(&mut d.bones,1..=3).text("Phalanges"));
    ui.checkbox(&mut d.thumb,"Avec un pouce").on_hover_text("En plus des autres doigts ; il se plie à l’opposé, pour venir contre eux");
    ui.checkbox(&mut d.other,"De l’autre côté").on_hover_text("Change le côté du pouce, et le sens dans lequel les doigts se plient");
    if ui.button(if had{"Refaire les doigts"}else{"✋ Ajouter les doigts"}).clicked(){pad.give_digits(hand);}
    if had{
        if ui.button("✏ Dessiner ces doigts").on_hover_text("Trace un tube autour de chaque doigt. Vous pouvez aussi les dessiner vous-même le long des os.").clicked(){pad.draw_digits(hand);}
        if ui.button("🗑 Retirer les doigts").on_hover_text("Les os seulement : les formes dessinées restent").clicked(){
            pad.checkpoint();pad.anatomy.drop_digits(hand);pad.trial.clear();pad.bench.picked=Some(hand);
        }
    }
    ui.separator();
}
impl SketchPad{
    pub(super) fn give_digits(&mut self,hand:usize){
        let [l,_,r,_]=if self.views[0].iter().all(|l|l.len()<2){crate::sketch::bounds(&vec![self.anatomy.points.clone()])}else{crate::sketch::bounds(&self.views[0])};
        let (want,side)=(self.digits,self.side.is_some());
        let mut a=self.anatomy.clone();
        if !a.set_digits(hand,&want,side,(l+r)*0.5){
            self.message=format!("Un squelette compte au plus {MOST} os : choisissez moins de doigts ou de phalanges.");
            return
        }
        self.checkpoint();self.trial.clear();
        self.anatomy=a;self.bench.picked=Some(hand);self.hold(false,false);
        self.message.clear();
    }
    /// The robot with two hands (used by the checks).
    pub(super) fn show_hand(&mut self){
        if let Some(k)=sheets().iter().position(|s|s.0=="Automate"){self.start_sheet(k);}
        self.loosen();
        self.digits=Digits{thumb:true,..Default::default()};
        for name in ["Main droite","Main gauche"]{if let Some(h)=self.anatomy.bones.iter().position(|b|b.name==name){self.give_digits(h);self.draw_digits(h);}}
    }
    /// A tube around each finger, thick enough to become a volume.
    pub(super) fn draw_digits(&mut self,hand:usize){
        self.checkpoint();
        for d in self.anatomy.digits(hand){
            let mut path=vec![self.anatomy.ends(d[0])[0]];
            path.extend(d.iter().map(|&b|self.anatomy.ends(b)[1]));
            let long:f32=path.windows(2).map(|w|crate::solid::dist(w[0],w[1])).sum();
            let [_,t,_,b]=crate::sketch::bounds(&self.views[0]);
            // The smallest shape that is not taken for a detail.
            let unit=((b-t)/7.65).max(1.);
            let r=(long*0.12).max(0.03*unit*unit/long.max(1.)).clamp(2.,8.);
            self.views[0].push(crate::anatomy::tube(&crate::solid::pieces::flow(&path),r));
            let line=self.views[0].len()-1;
            if self.anatomy.bones[hand].both{if let Some(s)=&mut self.side{s.set(line,crate::solid::profile::BOTH);}}
        }
        self.preview=None;
    }
}
