// Legs drawn by hand on a profile, in many ways: each one must be found on its flank.
use crate::anatomy::{tube,Anatomy};
use crate::obj3d::*;
use crate::paint::LINE;
use crate::sketch::{fit,Lines};
use crate::solid::{build,profile::{self,FromSide}};

/// Always the same draws for the same number.
struct Luck(u64);
impl Luck{
    fn next(&mut self)->f32{self.0=self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);((self.0>>40) as f32)/(1u64<<24) as f32}
    fn of(&mut self,a:f32,b:f32)->f32{a+(b-a)*self.next()}
    fn one_in(&mut self,n:usize)->bool{(self.next()*n as f32) as usize==0}
}
fn oval(x:f32,y:f32,w:f32,h:f32,lean:f32)->Vec<[f32;2]>{
    (0..=48).map(|k|{let a=k as f32*std::f32::consts::TAU/48.;let (p,q)=(w*a.cos(),h*a.sin());[x+p*lean.cos()-q*lean.sin(),y+p*lean.sin()+q*lean.cos()]}).collect()
}
/// A line drawn by a hand that trembles a little.
fn shaky(l:Vec<[f32;2]>,r:&mut Luck)->Vec<[f32;2]>{
    let (a,b,k)=(r.of(0.,6.),r.of(0.,6.),r.of(0.2,1.1));
    let l=crate::solid::resample(&l,70);
    l.iter().enumerate().map(|(i,p)|{let t=i as f32;[p[0]+k*(t*0.5+a).sin()+0.4*k*(t*1.4+b).sin(),p[1]+k*(t*0.45+b).cos()]}).collect()
}
/// A leg from a hip to a foot, with a tube, a closed outline, or an outline left open on top.
fn leg(hip:[f32;2],foot:[f32;2],style:usize,wide:f32,r:&mut Luck)->Vec<[f32;2]>{
    let knee=[(hip[0]+foot[0])*0.5+r.of(-14.,14.),(hip[1]+foot[1])*0.5];
    let toe=[foot[0]+r.of(6.,20.),foot[1]+r.of(0.,4.)];
    if style==0{return tube(&[hip,knee,foot,toe],wide*0.5)}
    let t=r.of(0.35,0.75);
    let v=vec![[hip[0]-wide*0.6,hip[1]],[knee[0]-wide*0.45,knee[1]],[foot[0]-wide*t*0.5,foot[1]-6.],[foot[0]-wide*t*0.5,foot[1]+4.],[toe[0]+3.,foot[1]+4.],
        [toe[0],foot[1]-4.],[foot[0]+wide*t*0.5,foot[1]-9.],[knee[0]+wide*0.45,knee[1]],[hip[0]+wide*0.6,hip[1]]];
    let mut v=v;
    if style==1{v.push([hip[0],hip[1]-wide*0.35]);v.push(v[0]);}
    shaky(v,r)
}
fn model(lines:&Lines,kind:usize)->Option<Object3D>{
    let mut o=fit(lines)?;
    o.side=Some(FromSide::default());
    if kind>0{o.anatomy=Anatomy::profile(kind).normalized(lines);}
    profile::mirror_skeleton(&mut o);
    Some(o)
}
/// What is wrong with the legs, given which lines go together (a leg alone goes with itself).
fn wrong(o:&Object3D,legs:&[(usize,usize)])->Option<String>{
    let f=profile::flanks(o);
    let at=|l:usize|f.iter().find(|v|v.0==l).copied();
    let mut limbs=vec![];
    for &(a,b) in legs{
        let (Some(p),Some(q))=(at(a),at(b)) else{return Some(format!("legs {a}, {b}: one is missing"))};
        if a==b&&p.2!=2{return Some(format!("leg {a}: flank {}",p.2))}
        if a!=b&&p.2*q.2!= -1{return Some(format!("legs {a}, {b}: flanks {} and {}",p.2,q.2))}
        if o.anatomy.active(){
            if p.3.is_none()||p.3!=q.3||limbs.contains(&p.3){return Some(format!("legs {a}, {b}: joints {:?} {:?}",p.3,q.3))}
            limbs.push(p.3);
        }
    }
    // Nothing else changes: body, head, neck and tail stay in the middle.
    let first=legs.iter().map(|l|l.0.min(l.1)).min().unwrap();
    f.iter().find(|v|v.0<first&&v.2!=0).map(|v|format!("shape {} is on flank {}",v.0,v.2))
}
/// The same, on the volumes themselves.
fn wrong_volume(o:&Object3D,legs:&[(usize,usize)])->Option<String>{
    let s=build(o)?;
    let at=|l:usize|s.parts.iter().filter(|p|p.piece==LINE+l as u32).map(|p|(p.verts.iter().map(|v|v[2]).sum::<f32>()/p.verts.len() as f32,p.mask)).collect::<Vec<_>>();
    legs.iter().find_map(|&(a,b)|{
        let mut v=at(a);if a!=b{v.extend(at(b));}
        (v.len()!=2||v[0].0*v[1].0>=0.||(v[0].0+v[1].0).abs()>0.35*v[0].0.abs().max(v[1].0.abs())||o.anatomy.active()&&v[0].1==v[1].1).then(||format!("legs {a}, {b}: {v:?}"))
    })
}
/// An animal and its legs: the lines, the pairs, and what was drawn.
fn animal(seed:u64,bird:bool)->(Lines,Vec<(usize,usize)>,String){
    let mut r=Luck(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)^77);
    for _ in 0..4{r.next();}
    let style=(r.next()*3.) as usize;
    let both=r.one_in(2);
    let mut lines:Lines=if bird{vec![shaky(oval(130.,170.,66.,38.,-0.35),&mut r),shaky(oval(195.,105.,27.,25.,0.),&mut r)]}
        else{vec![shaky(oval(140.,150.,78.,34.,0.),&mut r),shaky(oval(232.,92.,31.,27.,0.),&mut r),tube(&[[196.,138.],[222.,104.]],15.),tube(&[[66.,140.],[40.,118.],[28.,88.]],6.)]};
    let floor=if bird{r.of(262.,290.)}else{r.of(250.,290.)};
    let wide=if bird{r.of(7.,16.)}else{r.of(13.,28.)};
    // How deep the hip goes into the body: some stop at its edge.
    let deep=r.of(-3.,22.);
    let spread=r.of(8.,if bird{34.}else{46.});
    let lift=if both&&r.one_in(3){r.of(10.,38.)}else{0.};
    let mut pairs=vec![];
    let hips:&[f32]=if bird{&[138.]}else{&[190.,88.]};
    for (k,&x) in hips.iter().enumerate(){
        let edge=if bird{204.}else{178.};
        let shift=r.of(-6.,6.);
        let first=lines.len();
        lines.push(leg([x+shift,edge-deep],[x+shift+r.of(-10.,10.),floor],style,wide,&mut r));
        if both{
            let lift=if k==0{lift}else{0.};
            lines.push(leg([x+shift-spread*0.6,edge-deep],[x+shift-spread+r.of(-6.,6.),floor-lift],style,wide*r.of(0.85,1.1),&mut r));
            pairs.push((first,first+1));
        }else{pairs.push((first,first));}
    }
    let name=format!("{} style {style} both {both} wide {wide:.0} deep {deep:.0} spread {spread:.0} lift {lift:.0}",if bird{"bird"}else{"dog"});
    (lines,pairs,name)
}
#[test]
fn legs_are_found_however_they_are_drawn(){
    let run=|from:u64|{
        let (mut bad,mut all)=(vec![],0);
        for seed in (from..240).step_by(4){for (bird,kinds) in [(false,[0,2]),(true,[0,3])]{
            let (lines,pairs,name)=animal(seed,bird);
            for kind in kinds{
                all+=1;
                let e=match model(&lines,kind){
                    Some(o)=>wrong(&o,&pairs).or_else(||if seed%16<4{wrong_volume(&o,&pairs)}else{None}),
                    None=>Some("no model".into())
                };
                if let Some(e)=e{bad.push(format!("#{seed} kind {kind} {name}: {e}"));}
            }
        }}
        (bad,all)
    };
    let (mut bad,mut all)=(vec![],0);
    std::thread::scope(|t|{
        let list:Vec<_>=(0..4).map(|k|t.spawn(move||run(k))).collect();
        for h in list{let (b,n)=h.join().unwrap();bad.extend(b);all+=n;}
    });
    for b in bad.iter().take(50){println!("{b}");}
    assert!(bad.is_empty(),"{} of {all}",bad.len());
}

/// Runs the same check for many numbers, on four threads.
fn many(count:u64,check:impl Fn(u64)->Vec<String>+Sync)->Vec<String>{
    std::thread::scope(|t|{
        let list:Vec<_>=(0..4).map(|k|{let check=&check;t.spawn(move||(k..count).step_by(4).flat_map(check).collect::<Vec<_>>())}).collect();
        list.into_iter().flat_map(|h|h.join().unwrap()).collect()
    })
}
/// An animal drawn in a single line, legs included: one leg at each end, or both.
fn one_line(seed:u64)->(Vec<[f32;2]>,usize,String){
    let mut r=Luck(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)^1234);
    for _ in 0..4{r.next();}
    let four=r.one_in(2);
    let belly=r.of(170.,190.);
    let floor=r.of(250.,290.);
    // Some have legs as thick as their body, or a very thin body.
    let stout=!four&&r.one_in(2);
    let wide=if four{r.of(12.,20.)}else if stout{r.of(30.,56.)}else{r.of(13.,30.)};
    let belly=if stout{r.of(150.,belly)}else{belly};
    let apart=wide+r.of(9.,20.);
    let raised=if r.one_in(3){r.of(8.,28.)}else{0.};
    let mut hips=if four{vec![76.,76.+apart,190.-apart,190.]}else{vec![82.,190.]};
    for h in &mut hips{*h+=r.of(-3.,3.);}
    let mut v=vec![[40.,96.],[62.,118.],[120.,122.],[180.,118.],[208.,84.],[226.,66.],[250.,72.],[270.,92.],[262.,106.],[236.,112.],[220.,140.],[208.,165.]];
    for (k,&x) in hips.iter().enumerate().rev(){
        let floor=if k+1==hips.len(){floor-raised}else{floor-r.of(0.,4.)};
        let (lean,toe)=(r.of(-6.,6.),r.of(3.,12.));
        let t=wide*r.of(0.35,0.5);
        v.extend([[x+wide*0.5,belly],[x+lean+t,floor-14.],[x+lean+t+toe,floor-5.],[x+lean+t+toe,floor],[x+lean-t,floor],[x+lean-t,floor-14.],[x-wide*0.5,belly]]);
        if k>0{v.push([(x+hips[k-1])*0.5,belly-r.of(1.,8.)]);}
    }
    v.extend([[60.,160.],[52.,132.],[34.,102.],[40.,96.]]);
    let k=r.of(0.1,0.7);
    let v=crate::solid::resample(&v,220).iter().enumerate().map(|(i,p)|[p[0]+k*(i as f32*0.7).sin(),p[1]+k*(i as f32*0.55).cos()]).collect();
    (v,hips.len(),format!("one line, {} legs, wide {wide:.0} apart {apart:.0} raised {raised:.0} belly {belly:.0} floor {floor:.0}",hips.len()))
}
#[test]
fn legs_are_found_in_a_single_line(){
    let bad=many(160,|seed|{
        let (line,legs,name)=one_line(seed);
        [0,2].into_iter().filter_map(|kind|{
            let o=model(&vec![line.clone()],kind)?;
            let f:Vec<_>=profile::flanks(&o).into_iter().filter(|v|v.1).collect();
            let count=|s:i8|f.iter().filter(|v|v.2==s).count();
            let ok=f.len()==legs&&if legs==2{count(2)==2}else{count(1)==2&&count(-1)==2}
                &&(kind==0||[2,4].iter().all(|g|f.iter().filter(|v|v.3==Some(*g)).count()==legs/2));
            (!ok).then(||format!("#{seed} kind {kind} {name}: {f:?}"))
        }).collect()
    });
    for b in bad.iter().take(40){println!("{b}");}
    assert!(bad.is_empty(),"{} of 320",bad.len());
}
/// Feet drawn on their own go with their leg, and joints placed a little off change nothing.
#[test]
fn legs_keep_their_feet_and_forgive_the_joints(){
    let bad=many(160,|seed|{
        let bird=seed%2==1;
        let (mut lines,pairs,name)=animal(seed/2,bird);
        let mut r=Luck(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)^99);
        for _ in 0..4{r.next();}
        let mut legs:Vec<usize>=pairs.iter().flat_map(|p|[p.0,p.1]).collect();legs.dedup();
        let feet:Vec<(usize,usize)>=legs.iter().map(|&l|{
            // Around the end of the leg.
            let deep=lines[l].iter().map(|p|p[1]).fold(0.,f32::max);
            let end:Vec<_>=lines[l].iter().filter(|p|p[1]>deep-8.).collect();
            let low=[0,1].map(|k|end.iter().map(|p|p[k]).sum::<f32>()/end.len() as f32);
            lines.push(shaky(oval(low[0]+4.,low[1]-1.,r.of(9.,14.),r.of(5.,7.),0.),&mut r));
            (l,lines.len()-1)
        }).collect();
        let Some(mut o)=model(&lines,if bird{3}else{2}) else{return vec![format!("#{seed} no model")]};
        let (dx,dy)=(r.of(-0.5,0.5),r.of(-0.4,0.4));
        for p in o.anatomy.points.iter_mut(){p[0]+=dx;p[1]+=dy;}
        let f=profile::flanks(&o);
        let at=|l:usize|f.iter().find(|v|v.0==l).copied();
        let e=wrong(&o,&pairs).or_else(||feet.iter().find_map(|&(l,foot)|{
            let (a,b)=(at(l)?,at(foot));
            // A foot inside its leg is a detail on it.
            b.filter(|b|b.2!=a.2||b.3!=a.3).map(|b|format!("foot {foot} of {l}: {b:?}, leg {a:?}"))
        }));
        e.map(|e|format!("#{seed} {name}: {e}")).into_iter().collect()
    });
    for b in bad.iter().take(40){println!("{b}");}
    // Two feet drawn one over the other, with a leg that only reaches one of them, can be read both ways.
    assert!(bad.len()<=1,"{} of 160",bad.len());
}
/// Some of these animals: from the side, then from three quarters, then nearly from the front.
#[test]
#[ignore]
fn legs_picture(){
    let mut list:Vec<(Lines,usize)>=[(6,false),(44,false),(92,false),(239,false),(49,true),(46,true)].map(|(seed,bird)|(animal(seed,bird).0,if bird{3}else{2})).into();
    list.push((five_strokes(),2));list.push((five_strokes(),0));
    list.push((vec![thick_legs()],2));list.push((vec![thick_legs()],0));
    for seed in [0,45]{list.push((vec![one_line(seed).0],2));}
    let mut sheet=image::RgbaImage::new(1600,1800);
    for (k,(lines,kind)) in list.iter().enumerate(){for (v,yaw) in [0.,-0.75,-1.3].into_iter().enumerate(){
        let mut o=model(lines,*kind).unwrap();
        o.rot[0]=yaw;o.size=24.;o.width=1.5;
        let d=crate::model::Drawing{strokes:vec![],objects:vec![o]};
        let tile=crate::export::render_image(&d,&Camera::default(),960);
        let (x,y)=((k%2)*800+v*266,k/2*300);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,347,120,266,300).to_image(),x as i64,y as i64);
    }}
    sheet.save("shots/pattes.png").unwrap();
}
/// A thick animal in one line, whose legs are larger than its body.
fn thick_legs()->Vec<[f32;2]>{
    let line=vec![[1229.,112.],[1262.,128.],[1291.,151.],[1308.,185.],[1303.,220.],[1292.,252.],[1254.,282.],[1229.,292.],[1165.,305.],[1117.,318.],[1074.,338.],[1021.,367.],[1016.,385.],[1016.,406.],[1026.,460.],[1033.,500.],
        [1023.,559.],[1006.,603.],[999.,670.],[984.,740.],[984.,858.],[990.,903.],[1005.,935.],[1032.,980.],[1058.,1017.],[1104.,1060.],[1138.,1106.],[1155.,1150.],[1150.,1180.],[1135.,1203.],[1093.,1214.],[1048.,1212.],
        [1010.,1206.],[935.,1189.],[880.,1173.],[799.,1129.],[781.,1074.],[765.,1003.],[762.,972.],[769.,827.],[771.,737.],[773.,637.],[784.,577.],[810.,505.],[780.,507.],[712.,526.],[605.,552.],[494.,570.],[447.,585.],[435.,597.],
        [440.,615.],[467.,655.],[498.,713.],[516.,746.],[529.,800.],[529.,835.],[522.,878.],[500.,934.],[483.,960.],[460.,1012.],[489.,1061.],[521.,1094.],[544.,1138.],[528.,1170.],[503.,1176.],[468.,1176.],[392.,1165.],[343.,1142.],
        [287.,1103.],[250.,1062.],[247.,1035.],[239.,1010.],[262.,940.],[284.,890.],[297.,840.],[305.,775.],[305.,745.],[299.,707.],[274.,665.],[221.,605.],[215.,560.],[221.,505.],[246.,475.],[298.,442.],[384.,407.],[513.,376.],
        [614.,363.],[748.,342.],[808.,322.],[853.,298.],[896.,263.],[940.,214.],[998.,155.],[1040.,122.],[1072.,107.],[1132.,98.],[1165.,99.],[1198.,105.],[1229.,115.]];
    line.iter().map(|p:&[f32;2]|p.map(|v|v*0.25)).collect()
}
#[test]
fn thick_legs_in_a_single_line_are_found(){
    for kind in [0,2]{
        let o=model(&vec![thick_legs()],kind).unwrap();
        let f=profile::flanks(&o);
        assert_eq!(f.iter().filter(|v|v.1&&v.2==2).count(),2,"{f:?}");
        assert_eq!(f.iter().filter(|v|!v.1&&v.2==0).count(),1,"{f:?}");
        if kind==2{for g in [2,4]{assert!(f.iter().any(|v|v.3==Some(g)),"{f:?}");}}
        // No hip above the back.
        let line=crate::solid::resample(&o.ink[0],600);
        for p in build(&o).unwrap().parts.iter().filter(|p|p.verts.iter().all(|v|v[1]<2.5)){for v in &p.verts{
            let back=line.iter().filter(|q|(q[0]-v[0]).abs()<0.35).map(|q|q[1]).fold(f32::MIN,f32::max);
            assert!(back==f32::MIN||v[1]<back+0.1,"{v:?} over {back}");
        }}
        // Body, and four legs in 3D.
        assert_eq!(build(&o).unwrap().parts.len(),5);
    }
}
/// Another animal, whose outline was drawn in several strokes that meet end to end.
fn five_strokes()->Lines{
    let v:Vec<Vec<[f32;2]>>=vec![
        // Head, back and outside of the hind leg, down to its foot.
        vec![[1273.,77.],[1253.,70.],[1210.,64.],[1172.,58.],[1140.,55.],[1078.,55.],[1045.,58.],[1015.,64.],[994.,69.],[960.,82.],[932.,97.],[913.,119.],[903.,143.],[903.,227.],[893.,250.],[865.,274.],[840.,289.],[782.,309.],
            [715.,321.],[640.,333.],[583.,341.],[515.,345.],[453.,351.],[412.,354.],[343.,364.],[302.,372.],[267.,384.],[212.,423.],[180.,459.],[166.,482.],[163.,500.],[170.,530.],[196.,565.],[210.,590.],[234.,614.],[264.,634.],
            [285.,657.],[307.,691.],[329.,707.],[348.,727.],[361.,750.],[361.,784.],[350.,852.],[341.,896.],[330.,925.],[314.,970.],[311.,1032.],[322.,1070.],[336.,1085.],[380.,1107.],[415.,1115.],[429.,1118.]],
        // The rest of the foot and the inside of that leg.
        vec![[421.,1112.],[429.,1118.],[455.,1130.],[485.,1134.],[502.,1125.],[501.,1108.],[464.,1083.],[439.,1055.],[404.,1024.],[404.,1000.],[432.,953.],[442.,930.],[455.,908.],[468.,875.],[479.,833.],[491.,745.],[486.,710.],[478.,693.],
            [442.,655.],[422.,627.],[414.,600.],[408.,562.]],
        // The belly.
        vec![[408.,562.],[425.,571.],[485.,574.],[552.,575.],[628.,562.],[682.,539.],[765.,501.],[817.,479.],[843.,473.]],
        // The front leg.
        vec![[843.,473.],[831.,508.],[798.,560.],[768.,610.],[755.,642.],[751.,703.],[765.,737.],[790.,778.],[827.,832.],[841.,866.],[848.,911.],[863.,987.],[873.,1017.],[880.,1050.],[893.,1097.],[903.,1111.],[932.,1129.],[974.,1147.],
            [1022.,1164.],[1090.,1180.],[1125.,1185.],[1141.,1175.],[1148.,1154.],[1141.,1130.],[1120.,1103.],[1089.,1078.],[1045.,1048.],[1005.,1024.],[990.,1007.],[998.,985.],[997.,962.],[981.,920.],[964.,867.],[949.,826.],[940.,778.],[953.,738.],
            [981.,693.],[1000.,655.],[1005.,620.],[1004.,590.],[996.,530.],[986.,490.],[980.,469.]],
        // Chest, neck and muzzle.
        vec![[981.,471.],[981.,443.],[1005.,417.],[1055.,376.],[1082.,347.],[1113.,287.],[1130.,267.],[1147.,257.],[1240.,247.],[1310.,240.],[1335.,225.],[1355.,190.],[1350.,162.],[1325.,120.],[1300.,88.],[1274.,75.]]];
    v.into_iter().map(|l|l.into_iter().map(|p|p.map(|v|v*0.25)).collect()).collect()
}
#[test]
fn an_outline_in_several_strokes_is_one_animal(){
    let five=five_strokes();
    for lines in [vec![five.concat()],vec![five[0].clone(),five[1..].concat()],vec![five[0].clone(),five[1..3].concat(),five[3..].concat()],five]{for kind in [0,2]{
        let o=model(&lines,kind).unwrap();
        let f=profile::flanks(&o);
        assert_eq!((f.iter().filter(|v|v.1&&v.2==2).count(),f.len()),(2,3),"{} strokes: {f:?}",lines.len());
        let s=build(&o).unwrap();
        assert_eq!((s.parts.len(),s.details.len()),(5,0),"{} strokes",lines.len());
    }}
}
/// The same animals as in one line, cut anywhere, drawn in any order and either way, with ends
/// that miss each other or cross.
#[test]
fn legs_are_found_in_an_outline_cut_anywhere(){
    let bad=many(160,|seed|{
        let (line,legs,name)=one_line(seed);
        let mut r=Luck(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)^4321);
        for _ in 0..4{r.next();}
        let n=line.len()-1;
        let pieces=2+(r.next()*4.) as usize;
        let mut cuts:Vec<usize>=(0..pieces).map(|k|(((k as f32+r.of(0.1,0.9))/pieces as f32)*n as f32) as usize).collect();
        cuts.dedup();
        let mut lines:Lines=(0..cuts.len()).map(|k|{
            let (a,mut b)=(cuts[k],cuts[(k+1)%cuts.len()]);
            if b<=a{b+=n;}
            // A little short, or a little too long: up to a twentieth of the animal.
            let (a,b)=(a as i32+r.of(-1.49,1.49).round() as i32,b as i32+r.of(-1.49,1.49).round() as i32);
            let (dx,dy)=(r.of(-1.5,1.5),r.of(-1.5,1.5));
            let mut l:Vec<_>=(a..=b).map(|i|{let p=line[i.rem_euclid(n as i32) as usize];[p[0]+dx,p[1]+dy]}).collect();
            if r.one_in(2){l.reverse();}
            l
        }).filter(|l|l.len()>1).collect();
        let k=(r.next()*lines.len() as f32) as usize;lines.rotate_left(k);
        [0,2].into_iter().filter_map(|kind|{
            let f=profile::flanks(&model(&lines,kind)?);
            let ok=f.len()==legs+1&&f.iter().filter(|v|v.1).count()==legs;
            (!ok).then(||format!("#{seed} kind {kind} {} strokes {:?}, {name}: {f:?}",lines.len(),lines.iter().map(|l|l.len()).collect::<Vec<_>>()))
        }).collect()
    });
    for b in bad.iter().take(40){println!("{b}");}
    assert!(bad.is_empty(),"{} of 320",bad.len());
}
/// The hollows between the legs, the chest and the head are no open mouth, whether the head is
/// known or not; the same heads with a notch have one.
#[test]
fn legs_are_no_mouth(){
    let look=|lines:&Lines,head|{let mut m=crate::mouth::Mouth::new(true);crate::mouth::settle(&mut m,lines,head,true);(!m.low.is_empty()).then_some((m.line,m.low))};
    let bad=many(300,|seed|{
        let (one,_,name)=one_line(seed);
        let (many,_,other)=animal(seed,seed%2==0);
        [(vec![one],name),(many,other)].into_iter().flat_map(|(l,name)|[None,Some([[225.,95.],[262.,78.]])].into_iter().filter_map(move |h|look(&l,h).map(|m|format!("#{seed} {name} {h:?}: {m:?}"))).collect::<Vec<_>>()).collect()
    });
    for b in bad.iter().take(12){println!("{b}");}
    let own:Vec<_>=[vec![thick_legs()],five_strokes()].iter().map(|l|look(l,None)).collect();
    println!("{own:?}");
    assert!(bad.is_empty()&&own.iter().all(|o|o.is_none()),"{} of 1200",bad.len());
}
