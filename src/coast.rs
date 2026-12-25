use super::*;

type C=[u8;4];
const NIGHT:C=[16,29,49,255];
const INK:C=[10,20,36,255];
const BLUE:C=[39,69,91,255];
const SEA:C=[31,58,79,255];
const MIST:C=[110,156,165,255];
const LIGHT:C=[254,219,154,255];
const FIRE:C=[243,117,65,255];
const FOAM:C=[198,217,201,255];
const GOLD:C=[255,173,93,255];

struct Board(Vec<Stroke>);
impl Board {
    fn pen(&mut self,c:C,w:f32,p:&[[f32;2]]){
        self.0.push(Stroke{color:c,width:w,pts:p.to_vec()});
    }
    fn dash(&mut self,c:C,w:f32,x:f32,y:f32,x2:f32){
        self.pen(c,w,&[[x,y],[x2,y]]);
    }
    // Horizontal brush passes keep the artwork editable with the eraser.
    fn fill(&mut self,c:C,p:&[[f32;2]]){
        let min=p.iter().map(|q|q[1]).fold(540.,f32::min).max(0.);
        let max=p.iter().map(|q|q[1]).fold(0.,f32::max).min(540.);
        let mut y=min+1.;
        let mut xs=Vec::new();
        while y<max{
            xs.clear();
            let mut a=p[p.len()-1];
            for &b in p{
                if (a[1]>y)!=(b[1]>y){xs.push(a[0]+(b[0]-a[0])*(y-a[1])/(b[1]-a[1]));}
                a=b;
            }
            xs.sort_by(f32::total_cmp);
            for span in xs.chunks_exact(2){
                let x=span[0].max(0.);
                let end=span[1].min(960.);
                if end<=x{continue}
                let n=((end-x)/16.).ceil() as usize;
                self.0.push(Stroke{color:c,width:4.5,pts:(0..=n).map(|k|[x+(end-x)*k as f32/n as f32,y]).collect()});
            }
            y+=3.;
        }
        let mut edge=p.to_vec();
        edge.push(p[0]);
        self.pen(c,3.8,&edge);
    }
    fn sky(&mut self,t:f32){
        for i in 0..68{
            let u=i as f32/67.;
            let mut c=NIGHT;
            for k in 0..3{c[k]=(NIGHT[k] as f32+(MIST[k] as f32-NIGHT[k] as f32)*u.powf(1.45)) as u8;}
            self.dash(c,7.,0.,i as f32*5.,960.);
        }
        for i in 1..56 {
            self.dash(FOAM,if i%6==0{2.}else{1.},(i*179%960) as f32,(i*i*37%167) as f32,(i*179%960) as f32+0.4);
        }
        self.pen(LIGHT,115.,&[[717.,142.]]);
        for (x,y,w) in [(570.,157.,135.),(685.,168.,189.),(759.,151.,230.),(14.,218.,156.),(322.,253.,257.),(812.,210.,200.)]{
            let x=x-t*38.;
            self.fill([84,119,135,255],&[[x,y],[x+w*0.36,y-6.],[x+w*0.67,y-7.],[x+w,y+1.]]);
            self.dash(MIST,1.6,x+24.,y+6.,x+w*0.77);
        }
        self.fill([65,99,116,255],&[[0.,287.],[126.,276.],[325.,312.],[454.,302.],[515.,315.],[604.,303.],[712.,316.],[795.,292.],[828.,293.],[905.,258.],[960.,247.],[960.,340.],[0.,340.]]);
        self.fill(BLUE,&[[603.,333.],[775.,318.],[858.,307.],[902.,282.],[960.,274.],[960.,343.]]);
        for (x,y,s) in [(475.,91.,1.),(503.,79.,0.7),(528.,93.,0.5)]{
            let x=x+t*32.;let dy=s*(3.+(t*11.+s).sin()*6.);
            self.pen(INK,2.4,&[[x-11.*s,y-dy],[x-4.*s,y-2.],[x,y],[x+5.*s,y-3.],[x+14.*s,y-dy-1.]]);
        }
    }
    fn sea(&mut self,t:f32){
        for i in 0..42{
            let y=335.+i as f32*5.;
            let c=if i<8{[52,90,110,255]}else if i<20{SEA}else{NIGHT};
            self.dash(c,7.,0.,y,960.);
        }
        for i in 0..145{
            let x=(i*173%960) as f32+(t*7.+i as f32).sin()*11.;
            let y=337.+(i*i*17%193) as f32;
            self.dash(if i%6==0{MIST}else{BLUE},1.7,x,y,x+12.+(i%8) as f32*7.);
        }
        for i in 0..34{
            let y=338.+(i*i%153) as f32;
            let x=716.+(i as f32*13.+t*6.).sin()*(y-300.)*0.37;
            self.dash(if i%3==0{GOLD}else{LIGHT},2.1,x-10.,y,x+18.+(i%4) as f32*5.);
        }
    }
    fn beacon(&mut self,x:f32,y:f32,s:f32,t:f32){
        let end=y+55.+(t*3.1-1.).sin()*125.;
        self.fill([224,191,133,255],&[[x,y-3.],[960.,end-60.*s],[960.,end+61.*s],[x,y+3.]]);
        self.pen(LIGHT,2.,&[[x,y],[960.,end-57.*s]]);
        let pt=|a:f32,b:f32|[x+a*s,y+b*s];
        let mut poly=|c:C,pts:&[[f32;2]]|self.fill(c,&pts.iter().map(|p|pt(p[0],p[1])).collect::<Vec<_>>());
        poly(INK,&[[-34.,174.],[-20.,17.],[20.,17.],[35.,174.]]);
        poly(FOAM,&[[-6.,167.],[-4.,25.],[17.,25.],[30.,170.]]);
        poly(MIST,&[[-17.,166.],[-15.,25.],[-4.,25.],[-5.,169.]]);
        poly(FIRE,&[[-17.,58.],[20.,58.],[23.,87.],[-19.,87.]]);
        poly(INK,&[[-28.,12.],[28.,12.],[19.,26.],[-20.,26.]]);
        poly(INK,&[[-18.,12.],[-18.,-14.],[18.,-14.],[18.,12.]]);
        poly(INK,&[[-23.,-16.],[0.,-33.],[23.,-16.]]);
        poly(LIGHT,&[[-12.,-10.],[13.,-10.],[13.,8.],[-12.,8.]]);
        for a in [-27.,-20.,20.,27.]{self.pen(INK,2.,&[pt(a,0.),pt(a,13.)]);}
        self.pen(INK,2.,&[pt(-27.,0.),pt(27.,0.)]);
        self.pen(INK,2.,&[pt(0.,-31.),pt(0.,-44.)]);
        self.pen(GOLD,12.*s,&[pt(2.,0.)]);
        for b in [40.,103.,143.]{self.pen(INK,4.*s,&[pt(6.,b),pt(6.,b+9.)]);}
        let mut cliff=vec![[0.,y+130.*s]];
        for (a,b) in [(-147.,115.),(-90.,143.),(-45.,138.),(-28.,157.),(36.,154.),(57.,174.),(94.,184.),(108.,210.),(156.,222.),(171.,252.),(209.,259.),(236.,286.)]{cliff.push(pt(a,b));}
        cliff.push([0.,y+300.*s]);
        self.fill(INK,&cliff);
        for (a,b) in [(33.,161.),(82.,189.),(133.,224.),(-71.,153.),(-136.,129.)]{
            let shift=(a*3.1f32).sin()*17.;
            self.fill(NIGHT,&[pt(a-36.,b+58.),pt(a-12.,b+12.),pt(a,b),pt(a+19.,b+22.),pt(a+32.,b+29.),pt(a+52.,b+67.+shift)]);
            self.pen(BLUE,3.,&[pt(a-23.+shift,b+54.),pt(a-9.,b+32.),pt(a-15.,b+12.),pt(a,b),pt(a+13.,b+20.),pt(a+26.,b+24.)]);
            self.pen(MIST,1.8,&[pt(a-15.,b+12.),pt(a,b),pt(a+8.,b+11.)]);
        }
    }
    fn boat(&mut self,x:f32,y:f32,s:f32,t:f32){
        let tilt=(t*6.28).sin()*0.055;
        let p=|a:f32,b:f32|[x+s*a,y+s*(b+tilt*a)];
        for (c,shape) in [
            (INK,vec![[-106.,-43.],[101.,-27.],[81.,0.],[-74.,0.]]),
            (FIRE,vec![[-94.,-30.],[93.,-20.],[88.,-13.],[-88.,-22.]]),
            (INK,vec![[-36.,-33.],[-42.,-74.],[30.,-74.],[40.,-29.]]),
            (BLUE,vec![[-29.,-36.],[-35.,-68.],[25.,-68.],[31.,-32.]])
        ]{
            self.fill(c,&shape.iter().map(|q|p(q[0],q[1])).collect::<Vec<_>>());
        }
        for a in [-23.,-7.,9.]{
            self.pen(if t>0.42{LIGHT}else{MIST},9.*s,&[p(a,-59.),p(a+1.,-48.)]);
        }
        self.pen(INK,4.*s,&[p(-46.,-74.),p(37.,-74.)]);
        self.pen(INK,3.*s,&[p(4.,-73.),p(4.,-129.)]);
        self.pen(INK,2.*s,&[p(-22.,-97.),p(30.,-97.)]);
        self.pen(INK,1.3*s,&[p(-93.,-42.),p(4.,-119.),p(79.,-32.)]);
        self.pen(FIRE,6.*s,&[p(4.,-129.)]);
        self.pen(FOAM,1.8*s,&[p(-102.,-42.),p(-3.,-34.),p(96.,-28.)]);
        for a in [48.,62.,76.]{self.pen(INK,1.6*s,&[p(a,-30.),p(a,-46.)]);}
        self.pen(INK,1.6*s,&[p(48.,-46.),p(76.,-46.)]);
        for i in 0..9{
            let a=i as f32*24.-110.;
            let b=(t*9.+a).sin()*3.;
            self.pen(FOAM,1.8*s,&[p(a,b),p(a+9.,b-2.),p(a+20.,b)]);
        }
    }
}

fn scene(shot:usize,t:f32)->Drawing{
    let mut b=Board(vec![]);
    b.sky(t);
    b.sea(t);
    match shot{
        0=>{b.beacon(246.,128.,1.,t);b.boat(848.-t*144.,387.+4.*(t*6.).sin(),0.53,t);}
        1=>{
            b.boat(513.-t*68.,419.+13.*(t*6.).sin(),2.64,t);
            if t>0.42{b.fill([255,221,160,255],&[[0.,206.],[363.,258.],[365.,284.],[0.,321.]]);}
        }
        _=>{b.beacon(129.,210.,0.55,t);b.boat(701.-t*285.,442.+6.*(t*7.).sin(),1.15,t);}
    }
    for i in 0..6{
        let x=i as f32*202.-80.+(t*4.+i as f32).sin()*23.;
        let y=477.+(i as f32*7.9+t*7.).sin()*17.;
        let v=(i as f32*3.7+t*4.).sin()*23.;
        b.fill(INK,&[[x-65.,546.],[x+50.,y+19.],[x+98.+v,y+4.],[x+122.+v,y],[x+159.,y+14.],[x+182.,y+17.],[x+251.,546.]]);
        b.pen(BLUE,5.,&[[x+2.,y+39.],[x+53.,y+20.],[x+90.+v,y+11.],[x+111.+v,y+9.],[x+147.,y+15.]]);
        b.pen(MIST,2.,&[[x+66.,y+15.],[x+98.+v,y+3.],[x+123.+v,y],[x+148.,y+12.]]);
    }
    Drawing{strokes:b.0,objects:vec![]}
}

pub fn example_project()->Project{
    let mut panels=Vec::new();
    for (i,(title,action,sound,shot,count)) in [
        ("La veille","À la tombée du jour, le faisceau du phare balaie la passe. Un chalutier se détache dans la brume.","Vent du large. Une corne de brume au loin.",0,12),
        ("Le signal","Le roulis secoue la cabine. Une lumière traverse les vitres.","Radio, voix grésillante — « Je vous vois. »",2,9),
        ("La passe","Le chalutier change de cap et rejoint le chenal éclairé.","Le moteur reprend. Le vent retombe.",1,12)
    ].into_iter().enumerate(){
        let mut p=Panel::new(i+1);
        // A drawing with its own landscape: no ground line across it.
        p.camera=crate::obj3d::Camera::default();
        p.title=title.into();p.action=action.into();p.dialogue=sound.into();p.shot=shot;
        p.duration=count as f32/6.;
        for j in 0..count{
            let mut f=Frame::new(scene(i,j as f32/(count-1) as f32));
            f.hold=2;
            p.frames.push(f);
        }
        p.sketch=p.frames[count*2/3].drawing.clone();
        panels.push(p);
    }
    Project{name:"Le dernier passage".into(),fps:12,panels,looks:vec![],flow:true,rhythm:0,arc:0.}
}

#[test]
fn preview_coast(){
    let p=example_project();
    let mut img=crate::export::white(960,810);
    for (i,panel) in p.panels.iter().enumerate(){
        crate::export::render(&mut img,&panel.sketch,&panel.camera,if i==2{480}else{0},if i>0{540}else{0},if i>0{480}else{960},if i>0{270}else{540});
    }
    std::fs::create_dir_all("shots").unwrap();
    img.save("shots/coast.png").unwrap();
}
