use crate::obj3d::*;

pub type Lines = Vec<Vec<[f32;2]>>;

pub fn bounds(lines:&Lines)->[f32;4] {
    lines.iter().flatten().fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],|b,p|
        [b[0].min(p[0]),b[1].min(p[1]),b[2].max(p[0]),b[3].max(p[1])])
}

// Intersect the front outline with horizontal scan lines. The inner pair
// describes the torso, the outer pairs describe the arms and legs.
pub fn fit(lines:&Lines)->Option<Object3D>{
    let [left,top,right,bottom]=bounds(lines);
    let height=bottom-top;
    if height<12. || !(0.045..5.0).contains(&((right-left)/height)){return None}
    let mut rows:Vec<Vec<f32>>=vec![vec![];100];
    for line in lines{
        for seg in line.windows(2){
            let [x,y]=seg[0]; let [u,v]=seg[1];
            for (i,row) in rows.iter_mut().enumerate(){
                let at=top+height*(i as f32+0.5)/100.;
                if (y>at)!=(v>at){
                    row.push((x+(u-x)*(at-y)/(v-y)-left)/height*7.65);
                }
            }
        }
    }
    for row in &mut rows{
        row.sort_by(f32::total_cmp);
        row.dedup_by(|a,b|(*a-*b).abs()<0.025);
    }
    let span=|r:&Vec<f32>|r.last().unwrap_or(&0.)-r.first().unwrap_or(&0.);
    if rows.iter().filter(|r|span(r)>0.08).count()<20{return None}
    let median=|mut a:Vec<f32>,fallback:f32|{
        a.sort_by(f32::total_cmp);a.get(a.len()/2).copied().unwrap_or(fallback)
    };
    let width=|a:usize,b:usize|median(rows[a..b].iter().filter(|r|r.len()>=2).map(span).collect(),1.);
    let neck=(10..29).filter(|&i|span(&rows[i])>0.08)
        .min_by(|&a,&b|width(a,a+3).total_cmp(&width(b,b+3))).unwrap_or(14);
    let head_w=width(neck/4,neck*3/4);
    let shoulder=(neck+7).min(32);
    let body=|i:usize|{
        let r=&rows[i];
        if r.len()>=6 {r[r.len()-3]-r[2]} else {span(r)*0.66}
    };
    let chest=median((shoulder+3..shoulder+10).map(body).filter(|&w|w>0.2).collect(),1.42);
    let waist=median((39..45).map(body).filter(|&w|w>0.2).collect(),chest*0.8);
    let side=|r:&Vec<f32>|(r[1]-r[0]+r[r.len()-1]-r[r.len()-2])*0.5;
    let arm=median(rows[shoulder+4..45].iter().filter(|r|r.len()>=6).map(side).collect(),chest*0.26).clamp(0.19,0.84);
    let thigh=median(rows[61..72].iter().filter(|r|r.len()>=4).map(side).collect(),width(62,70)*0.44).clamp(0.28,1.22);
    let crotch=(46..68).find(|&i|rows[i..i+4].iter().all(|r|r.len()==4 && r[2]-r[1]>0.04)).unwrap_or(55);
    let hips=width(crotch+2,crotch+7).clamp(0.8,2.7);
    let end=(42..66).rev().find(|&i|rows[i].len()>=6).unwrap_or(55);
    let t=find("studio_adulte")?;
    if !t.is_studio(){return None}
    let mut o=Object3D::new(t,[480.,270.],[40,43,56,255]);
    o.rot=[0.;3];
    o.style.waist=(waist/chest/0.79).clamp(0.77,1.4);
    o.style.jaw=(width(neck*3/4,neck)/head_w.max(0.1)*1.25).clamp(0.72,1.28);
    let point=|x:f32,i:usize|[x,3.825-0.0765*i as f32,0.];
    let pivot=|i:usize|t.bones[i].pivot;
    let mut map=vec![Aff::id();16];
    let mut set=|i:usize,a:V3,b:V3,c:V3,d:V3,w:f32,z:f32|{
        let orig=sub(b,a);let dest=sub(d,c);
        let m=mm(&frame_y(dest,[0.,0.,1.]),&mm(&diag([w,len(dest)/len(orig),z]),&transpose(&frame_y(orig,[0.,0.,1.]))));
        map[i]=Aff{m,t:sub(c,mv(&m,a))};
    };
    let hw=(head_w/0.73).clamp(0.62,2.8);
    set(3,pivot(3),add(pivot(3),[0.,0.88,0.]),point(0.,neck),point(0.,0),hw,hw);
    set(2,pivot(2),pivot(3),point(0.,shoulder),point(0.,neck),hw.sqrt(),hw.sqrt());
    let belt=crotch-10;
    let cw=(chest/1.44).clamp(0.54,1.98);
    set(1,pivot(1),[0.,pivot(4)[1],0.],point(0.,belt),point(0.,shoulder),cw,cw.sqrt());
    set(0,pivot(1),[0.,pivot(10)[1],0.],point(0.,belt),point(0.,crotch-3),hips/1.44,(hips/1.44).sqrt());
    for (sign,i) in [(1.,4),(-1.,7)]{
        let mid=(right-left)*3.825/height;
        let outside=|r:&Vec<f32>| if sign>0.{r[r.len()-1]-mid}else{mid-r[0]};
        let reach=median(rows[shoulder+3..end].iter().filter(|r|r.len()>=4)
            .map(|r|outside(r)-arm*0.45).collect(),0.95*cw).clamp(0.8*cw,6.);
        let start=point(sign*reach*0.92,shoulder);
        let wrist=median(rows[end-6..end].iter().filter(|r|r.len()>=4)
            .map(|r|outside(r)-arm*0.5).collect(),reach).clamp(0.7*reach,1.4*reach);
        let hand=point(sign*wrist,end-4);
        let elbow=lerp(start,hand,0.51);
        let scale=arm/0.39;
        set(i,pivot(i),pivot(i+1),start,elbow,scale,scale);
        set(i+1,pivot(i+1),pivot(i+2),elbow,hand,scale,scale);
        set(i+2,pivot(i+2),add(pivot(i+2),[0.,-0.53,0.]),hand,point(hand[0],end+2),scale,scale);
        let j=i+6;
        let hip=point(sign*hips*0.27,crotch-3);
        let foot=point(sign*((width(87,94)-thigh*0.55)*0.5).clamp(0.2,1.55),96);
        let knee=lerp(hip,foot,0.51);
        let scale=thigh/0.59;
        set(j,pivot(j),pivot(j+1),hip,knee,scale,scale);
        set(j+1,pivot(j+1),pivot(j+2),knee,foot,scale,scale);
        set(j+2,pivot(j+2),add(pivot(j+2),[0.,-0.38,0.]),foot,point(foot[0],100),scale,scale.sqrt());
    }
    o.shape=map;
    o.roundness=0.65;
    o.ink=lines.iter().filter(|l|l.len()>1).map(|line|line.iter().map(|p|
        [(p[0]-(left+right)*0.5)*7.65/height,((top+bottom)*0.5-p[1])*7.65/height]).collect()).collect();
    o.size=310./7.65_f32.max((right-left)*7.65/height);
    Some(o)
}

#[test]
fn sketch_to_pose(){
    assert!(fit(&vec![]).is_none());
    let mut outline=crate::ink::robot();
    let mut o=fit(&outline).unwrap();
    let cam=Camera::default();
    o.size=45.;
    let initial=o.pose(&cam).unwrap();
    for p in outline.iter_mut().flatten(){p[0]*=1.3;}
    assert_ne!(fit(&outline).unwrap().shape,o.shape);
    let mut sheet=image::RgbaImage::new(1200,460);
    for (i,yaw) in [0.,0.74,1.5708,0.2].into_iter().enumerate(){
        o.rot[0]=yaw;
        if i==3{o.set_joint(4,[0.,0.,1.]);o.set_joint(5,[0.,0.,1.]);}
        o.size=45.;
        let d=crate::model::Drawing{strokes:vec![],objects:vec![o.clone()]};
        let tile=crate::export::render_image(&d,&cam,960);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,330,40,300,460).to_image(),i as i64*300,0);
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/sketch.png").unwrap();
    o.rot[0]=0.;
    let after=o.pose(&cam).unwrap();
    assert_eq!(after[0].c,initial[0].c);
    assert_ne!(after[19].c,initial[19].c);
    let saved=serde_json::to_string(&o).unwrap();
    assert_eq!(o,serde_json::from_str(&saved).unwrap());
}

#[test]
fn irregular_ink_survives_conversion(){
    let mut drawing=crate::ink::robot();
    drawing[0].insert(1,[113.,19.5]);
    let mut o=fit(&drawing).unwrap();
    let cam=Camera::default();
    let ink=crate::ink::render(&o,&cam);
    assert_eq!(ink.len(),drawing.len());
    for (source,result) in drawing.iter().zip(&ink){
        assert_eq!(source.len(),result.pts.len());
        for (src,dst) in source.iter().zip(&result.pts){
            for k in 0..2 {
                let delta=(src[k]-drawing[0][0][k])*o.size*7.65/298.;
                assert!((dst[k]-ink[0].pts[0][k]-delta).abs()<0.001);
            }
        }
    }
    o.rot[0]=0.7;
    let turned=crate::ink::render(&o,&cam);
    assert!(!turned.is_empty() && ink!=turned);
    o.set_joint(4,[0.,0.,0.6]);
    assert!(turned!=crate::ink::render(&o,&cam));
    let baked=crate::library::bake(&o,"robot","Robot").unwrap();
    let copy=Object3D::new(&baked,o.pos,o.color);
    assert_eq!(copy.ink,o.ink);
}

// An original owl with two views to illustrate the forward projection of the beak.
pub fn owl()->[Lines;2]{
    fn oval(x:f32,y:f32,w:f32,h:f32)->Vec<[f32;2]>{
        (0..=48).map(|k|{
            let a=k as f32*std::f32::consts::TAU/48.;
            [x+w*a.cos(),y+h*a.sin()]
        }).collect()
    }
    let half=vec![[150.,44.],[180.,47.],[203.,40.],[227.,21.],[224.,53.],
        [215.,72.],[228.,86.],[235.,110.],[232.,132.],[220.,149.],
        [210.,156.],[227.,173.],[238.,204.],[243.,244.],[238.,258.],
        [214.,242.],[207.,254.],[193.,267.],[195.,281.],[211.,289.],
        [207.,296.],[162.,296.],[161.,283.],[169.,276.],[168.,271.],[150.,273.]];
    let mut outline=half.clone();
    outline.extend(half.iter().rev().map(|p|[300.-p[0],p[1]]));
    let mut front=vec![outline,vec![[136.,121.],[150.,112.],[164.,121.],[150.,143.],[136.,121.]]];
    for s in [-1.,1.]{
        let x=150.+s*38.;
        front.push(oval(x,97.,31.,34.));
        front.push(oval(x,99.,13.,18.));
        front.push(oval(x-3.,94.,4.,5.));
        front.push(vec![[150.+s*60.,157.],[150.+s*52.,187.],[150.+s*55.,220.],[150.+s*64.,242.]]);
        for j in 0..3{
            let y=176.+j as f32*20.;
            front.push(vec![[150.+s*7.,y],[150.+s*18.,y+9.],[150.+s*30.,y]]);
        }
    }
    let side=vec![vec![[139.,21.],[163.,50.],[191.,59.],[209.,80.],[214.,111.],
        [250.,124.],[210.,142.],[192.,157.],[207.,178.],[214.,212.],[206.,246.],
        [177.,269.],[173.,280.],[203.,291.],[195.,296.],[136.,296.],[133.,273.],
        [106.,253.],[63.,255.],[79.,222.],[84.,181.],[98.,153.],[83.,129.],
        [80.,98.],[95.,65.],[128.,45.],[139.,21.]]];
    [front,side]
}

#[test]
fn two_view_volume(){
    let [face,side]=owl();
    let mut o=fit(&face).unwrap();
    let cam=Camera::default();
    let front=strokes(&[o.clone()],&cam);
    o.rot[0]=-std::f32::consts::FRAC_PI_2;
    let before=strokes(&[o.clone()],&cam);
    o.profile=side;
    assert!(strokes(&[o.clone()],&cam)!=before);
    o.rot[0]=0.;
    assert!(strokes(&[o.clone()],&cam)==front);
    let mut sheet=image::RgbaImage::new(1600,460);
    for (i,yaw) in [0.,-0.72,-std::f32::consts::FRAC_PI_2,0.68].into_iter().enumerate(){
        o.rot[0]=yaw;
        if i==3 {o.rot[1]=-0.59;}
        o.size=49.;
        let d=crate::model::Drawing{strokes:vec![],objects:vec![o.clone()]};
        let tile=crate::export::render_image(&d,&cam,960);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,280,40,400,460).to_image(),i as i64*400,0);
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/owl.png").unwrap();
    o.depth_zones=[0.35,-0.15,0.2];
    let copy:Object3D=serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
    assert_eq!(copy,o);
}
