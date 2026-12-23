// A relief made from the actual ink. Source points stay in model coordinates.
// Only the rig is shared with the mannequin.
use crate::obj3d::*;
use crate::model::Stroke;
use crate::sketch::Lines;
use std::collections::VecDeque;

pub fn robot()->Lines {
    vec![
        vec![[82.,11.],[206.,15.],[213.,71.],[165.,72.],[165.,85.],[214.,84.],
        [218.,97.],[250.,97.],[251.,143.],[245.,143.],[245.,182.],[260.,184.],
        [256.,205.],[242.,206.],[239.,193.],[231.,194.],[228.,207.],[217.,205.],
        [217.,181.],[229.,180.],[228.,141.],[219.,139.],[218.,114.],[209.,113.],
        [203.,185.],[189.,186.],[190.,230.],[202.,232.],[201.,277.],[218.,282.],
        [220.,309.],[160.,306.],[161.,231.],[169.,230.],[169.,186.],[127.,188.],
        [126.,247.],[135.,247.],[137.,308.],[72.,305.],[72.,280.],[92.,275.],
        [91.,247.],[103.,246.],[105.,187.],[88.,184.],[86.,113.],[73.,112.],
        [68.,154.],[73.,159.],[70.,180.],[52.,189.],[33.,178.],[35.,156.],
        [48.,151.],[48.,95.],[86.,94.],[86.,82.],[137.,85.],[137.,72.],[80.,69.],[82.,11.]],
        vec![[98.,29.],[191.,31.],[190.,55.],[96.,52.],[98.,29.]],
        vec![[113.,36.],[112.,45.]],vec![[174.,37.],[173.,47.]],
        vec![[111.,108.],[187.,106.],[184.,149.],[110.,152.],[111.,108.]],
        vec![[120.,131.],[134.,129.],[143.,117.],[151.,141.],[161.,124.],[175.,124.]],
        vec![[100.,162.],[132.,164.]],vec![[99.,170.],[132.,172.]],
        vec![[161.,277.],[201.,277.]],vec![[92.,275.],[135.,277.]]
    ]
}

pub(crate) struct Rig {
    anatomy:crate::anatomy::Anatomy,
    world:Vec<Aff>,
    pivots:Vec<V3>,
}
impl Rig {
    pub(crate) fn new(o:&Object3D,cam:&Camera)->Self{
        if o.anatomy.active(){
            return Self{anatomy:o.anatomy.clone(),world:o.anatomy.world(o,cam),pivots:vec![]}
        }
        let t=o.template().unwrap();
        let g=o.global(cam);
        let mut world=Vec::new();
        let mut pivots=Vec::new();
        for (i,b) in t.bones.iter().enumerate(){
            let p=o.shape.get(i).map_or(b.pivot,|a|a.apply(b.pivot));
            pivots.push(p);
            let r=euler(o.joint(i));
            let parent=b.parent.map_or(g,|j|world[j]);
            world.push(parent.then(&Aff{m:r,t:sub(p,mv(&r,p))}));
        }
        Self{world,pivots,anatomy:Default::default()}
    }
    pub(crate) fn skin(&self,x:f32,y:f32)->Aff {
        if self.anatomy.active(){return self.anatomy.skin(&self.world,x,y)}
        let p=[x,y,0.];
        let mut weights=[0.;16];
        let mut sum=0.;
        for i in 0..16 {
            let a=self.pivots[i];
            let b=match i {
                0=>self.pivots[1],1=>self.pivots[2],2|4|5|7|8|10|11|13|14=>self.pivots[i+1],
                3=>[a[0],3.825,0.],_=>add(a,[0.,-0.35,0.])
            };
            let d=sub(b,a);
            let near=lerp(a,b,(dot(sub(p,a),d)/dot(d,d).max(0.001)).clamp(0.,1.));
            let q=sub(p,near);
            let mut dist=dot(q,q)+0.045;
            if i==1 {
                // A broad chassis should move with the torso, not the closest wrist.
                let half=(self.pivots[4][0]-self.pivots[7][0]).abs()*0.35;
                dist=(q[0].abs()-half).max(0.).powi(2)+q[1]*q[1]+0.065;
            }
            if i==3 {dist*=0.52;}
            if (4..10).contains(&i) && y>self.pivots[4][1]+0.24 {dist*=18.;}
            if (4..10).contains(&i) {
                let root=if i<7 {4}else{7};
                let local_x=x*self.pivots[root][0].signum();
                let limit=self.pivots[root][0].abs()*0.8;
                let influence=((local_x-limit+0.12)/0.28).clamp(0.,1.);
                dist/=influence.max(0.001);
            }
            weights[i]=1./dist.powi(3);
            sum+=weights[i];
        }
        let mut a=Aff{m:[[0.;3];3],t:[0.;3]};
        for (w,f) in weights.into_iter().zip(&self.world){
            let k=w/sum;
            if k<0.000001{continue}
            a.t=add(a.t,mul(f.t,k));
            for j in 0..3{a.m[j]=add(a.m[j],mul(f.m[j],k));}
        }
        a
    }
}

// Grid in source space. Close tiny pen gaps, flood from outside, then
// inflate each enclosed region with a rounded front and back.
struct Relief {
    n:usize, step:f32, mid:f32, inside:Vec<bool>, z:Vec<f32>, front_extra:Vec<f32>, center:Vec<f32>, shift:Vec<f32>
}
impl Relief {
    fn new(lines:&Lines,round:f32)->Self{
        let extent=lines.iter().flatten().map(|p|p[0].abs().max(p[1].abs())).fold(0.,f32::max);
        let n=200usize;
        let mid=n as f32*0.5;
        let step=extent.max(0.01)/(mid-6.);
        let mut wall=vec![false;n*n];
        for line in lines{
            for s in line.windows(2){
                let a=s[0];let b=s[1];
                let count=(((a[0]-b[0]).hypot(a[1]-b[1])/step*2.).ceil() as usize).max(1);
                for i in 0..=count{
                    let f=i as f32/count as f32;
                    let [x,y]=[0,1].map(|j|((a[j]+(b[j]-a[j])*f)/step+mid).round() as usize);
                    for dy in y-1..=y+1{for dx in x-1..=x+1{wall[dy*n+dx]=true;}}
                }
            }
        }
        let mut outside=vec![false;n*n];
        let mut queue=VecDeque::from([0usize]);
        while let Some(i)=queue.pop_front(){
            if i>=n*n||wall[i]||outside[i]{continue}
            outside[i]=true;
            queue.extend([i.wrapping_sub(n),i+n,i.wrapping_sub(1),i+1]);
        }
        let mut inside=vec![false;n*n];
        let mut interior=Vec::new();
        for i in n+1..n*n-n-1{
            inside[i]=![i,i-1,i+1,i-n,i+n].iter().any(|&j|outside[j]);
        }
        // Closed limb outlines may enclose empty space against the torso.
        // Union their interiors instead of filling the spaces between fingers.
        let closed:Vec<_>=lines.iter().filter(|l|l.len()>=4 &&
            (l[0][0]-l[l.len()-1][0]).hypot(l[0][1]-l[l.len()-1][1])<step*2.).collect();
        if closed.len()>=4{
            let mut filled=vec![false;n*n];
            for line in closed{
                let mut cuts=vec![];
                for row in 0..n{
                    let y=(row as f32-mid)*step;
                    cuts.clear();
                    for s in line.windows(2){
                        let [x1,y1]=s[0];let [x2,y2]=s[1];
                        if (y1>y)!=(y2>y){cuts.push(((x1+(x2-x1)*(y-y1)/(y2-y1))/step+mid).round() as usize);}
                    }
                    cuts.sort_unstable();
                    for pair in cuts.chunks_exact(2){
                        filled[row*n+pair[0]..=row*n+pair[1]].fill(true);
                    }
                }
            }
            if filled.iter().filter(|&&b|b).count()*10>inside.iter().filter(|&&b|b).count()*7{
                inside=filled;
            }
        }
        // Solve Δ(z²) = -2 on the silhouette with zero depth at the rim.
        // On a long strip this gives a circular cross section. On a disk
        // it gives an ellipsoid. Each narrow limb inflates independently.
        for i in n..n*n-n{
            if inside[i] && inside[i-1] && inside[i+1] && inside[i-n] && inside[i+n]{
                interior.push(i);
            }
        }
        let mut z=vec![0f32;n*n];
        for _ in 0..110{
            let mut change=0f32;
            for &i in &interior {
                let target=(2.+z[i-1]+z[i+1]+z[i-n]+z[i+n])*0.25;
                let delta=1.86*(target-z[i]);
                z[i]+=delta;
                change=change.max(delta.abs());
            }
            if change<0.003{break}
        }
        let exponent=0.65-0.23*round.clamp(0.,1.);
        for &i in &interior{
            z[i]=(z[i].max(0.)*step*step).powf(exponent);
        }
        Self{n,step,mid,inside,z,front_extra:vec![0.;n*n],center:vec![0.;n],shift:vec![0.;n*n]}
    }
    // Match each horizontal slice to the outer limits of the second view.
    // The local relief keeps thin limbs rounded. The slice centre also moves,
    // so a nose or a belly can extend forwards without growing backwards.
    fn apply_profile(&mut self,o:&Object3D){
        let [l,t,r,b]=crate::sketch::bounds(&o.profile);
        let n=self.n;
        let original=self.z.clone();
        let mut spans=vec![None;n];
        let mut arms=vec![None;n];
        let mut ear_width=vec![None;n];
        let mut snout=vec![None;n];
        let mut nose_length=0f32;
        // Find the middle of the standing figure from the lower legs. A
        // reaching hand or a long nose can skew the overall bounding box.
        let bounds=|line:&Vec<[f32;2]>|line.iter().fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],
            |a,p|[a[0].min(p[0]),a[1].min(p[1]),a[2].max(p[0]),a[3].max(p[1])]);
        let mut parts=vec![];
        if b>t && r>l {
            let h=b-t;
            let mut legs=vec![];
            for line in &o.profile{
                for w in line.windows(2){
                    let [x,y]=w[0];let [u,v]=w[1];
                    let at=t+h*0.78;
                    if (y>at)!=(v>at){legs.push(x+(u-x)*(at-y)/(v-y));}
                }
            }
            legs.sort_by(f32::total_cmp);
            let spine=if legs.len()>=2{(legs[0]+legs[legs.len()-1])*0.5}else{(l+r)*0.5};
            let boxes:Vec<_>=o.profile.iter().map(bounds).collect();
            let torso=boxes.iter().enumerate().filter(|(_,a)|{
                let [x,y,u,v]=**a;
                x<spine && u>spine && (0.18..0.42).contains(&((y-t)/h)) &&
                    (0.47..0.72).contains(&((v-t)/h)) && (u-x)>h*0.11
            }).max_by(|(_,a),(_,b)|(spine-a[0]).total_cmp(&(spine-b[0]))).map(|(i,_)|i);
            let head=boxes.iter().enumerate().filter(|(_,a)|{
                a[0]<spine && a[2]>spine && a[1]<t+h*0.15 && a[3]<t+h*0.44 && a[3]>t+h*0.19
            }).max_by(|(_,a),(_,b)|(a[3]-a[1]).total_cmp(&(b[3]-b[1]))).map(|(i,_)|i);
            for (j,&[x,y,u,v]) in boxes.iter().enumerate(){
                let arm=torso.is_some_and(|k| k!=j && y>t+0.19*h && v<t+0.74*h &&
                    u>boxes[k][2]+0.02*h && x>spine-0.09*h);
                let ear=y<t+0.05*h && v<t+0.19*h && u-x<h*0.13;
                parts.push((arm,ear));
            }

            for (row,span) in spans.iter_mut().enumerate(){
                let f=0.5-(row as f32-self.mid)*self.step/7.65;
                let y=t+f*(b-t);
                let mut nose=f32::MIN;
                let mut low=f32::MAX;
                let mut high=f32::MIN;
                let (mut skull_left,mut skull_right)=(f32::MAX,f32::MIN);
                for (j,line) in o.profile.iter().enumerate(){
                    let (mut a,mut d)=(f32::MAX,f32::MIN);
                    for seg in line.windows(2){
                        let [x1,y1]=seg[0];let [x2,y2]=seg[1];
                        if (y1>y)!=(y2>y){
                            let x=x1+(x2-x1)*(y-y1)/(y2-y1);
                            a=a.min(x);d=d.max(x);
                        }
                    }
                    if a>d{continue}
                    if parts[j].0{
                        if d>a && boxes[j][1]<t+0.39*h {
                            arms[row]=Some((spine-(a+d)*0.5)*7.65/h);
                        }
                        continue;
                    }
                    if parts[j].1{ear_width[row]=Some((d-a)*3.825/h);continue}
                    if f<0.37 && boxes[j][3]-boxes[j][1]<0.055*h && boxes[j][0]>spine+0.14*h{
                        nose=nose.max(d);continue;
                    }
                    if Some(j)==head{skull_left=a;skull_right=d;}
                    low=low.min(a);high=high.max(d);
                }
                if f<0.39 && skull_right>skull_left{
                    if nose>high{nose_length=nose_length.max((nose-high)*7.65/h);}
                    if skull_right>spine+1.5*(spine-skull_left) && f>0.15{
                        skull_right=spine+(spine-skull_left).max(0.06*h);
                    }
                }
                if skull_right>skull_left && high>skull_right && f<0.39{
                    snout[row]=Some((high-skull_right)*7.65/h);
                    high=skull_right;
                }
                if high>low{
                    let scale=3.825/(b-t);
                    *span=Some(((2.*spine-low-high)*scale,(high-low)*scale));
                }
            }
        }
        // Reject narrow side-view outliers before interpolating over gaps.
        // Work on the two edges separately to keep the opposite side stable.
        let raw=spans.clone();
        for row in 3..n-3{
            let Some((c,d))=raw[row] else{continue};
            let edge=|side:f32|{
                let mut values:Vec<_>=raw[row-3..=row+3].iter().flatten().map(|(x,r)|x+side*r).collect();
                values.sort_by(f32::total_cmp);
                let median=values[values.len()/2];
                (c+side*d).clamp(median-0.09,median+0.09)
            };
            let front=edge(-1.);let back=edge(1.);
            spans[row]=Some(((back+front)*0.5,(back-front)*0.5));
        }
        // Continue the centre line to the outermost grid pixels at each tip.
        if let Some((i,Some((a,_))))=spans.iter().copied().enumerate().find(|(_,s)|s.is_some()){
            spans[..i].fill(Some((a,0.)));
        }
        if let Some((i,Some((a,_))))=spans.iter().copied().enumerate().rev().find(|(_,s)|s.is_some()){
            spans[i+1..].fill(Some((a,0.)));
        }
        let mut last=None;
        for row in 0..n {
            if let Some((c,d))=spans[row]{
                if let Some((j,a,b))=last{
                    for k in j+1..row{
                        let f=(k-j) as f32/(row-j) as f32;
                        spans[k]=Some((a*(1.-f)+c*f,b*(1.-f)+d*f));
                    }
                }
                last=Some((row,c,d));
            }
        }
        // A short, sharp projection in profile can belong to a small closed
        // feature in the front drawing. Separate it from the underlying head
        // before scaling the slices so it cannot pull the eyes or cheeks forward.
        for line in &o.ink {
            if line.len()<4 {continue}
            let start=line[0];
            let end=line[line.len()-1];
            if (start[0]-end[0]).hypot(start[1]-end[1])>0.14 {continue}
            let [xmin,ymin,xmax,ymax]=line.iter().fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],|v,p|
                [v[0].min(p[0]),v[1].min(p[1]),v[2].max(p[0]),v[3].max(p[1])]);
            if xmin>=0. || xmax<=0. || xmax-xmin>1.65 || ymin<0. || ymax-ymin>1.65 {continue}
            let lo=((ymin/self.step+self.mid).floor() as usize).saturating_sub(1);
            let hi=((ymax/self.step+self.mid).ceil() as usize+1).min(n-1);
            if hi<=lo+3 {continue}
            let (Some((a,b)),Some((c,d)))=(spans[lo],spans[hi]) else{continue};
            let baseline=|row:usize| (a-b)+(c-d-a+b)*(row-lo) as f32/(hi-lo) as f32;
            let peak=(lo+1..hi).filter_map(|row|spans[row].map(|(m,r)|baseline(row)-m+r)).fold(0.,f32::max);
            if peak<0.22 || peak<(ymax-ymin)*0.28 {continue}
            for row in lo+1..hi{
                let Some((mid,radius))=spans[row] else{continue};
                let extra=(baseline(row)-mid+radius).max(0.);
                spans[row]=Some((mid+extra*0.5,radius-extra*0.5));
                let y=(row as f32-self.mid)*self.step;
                let (mut left,mut right)=(xmax,xmin);
                for pair in line.windows(2){
                    let [x1,y1]=pair[0];let [x2,y2]=pair[1];
                    if (y1>y)!=(y2>y){
                        let x=x1+(x2-x1)*(y-y1)/(y2-y1);
                        left=left.min(x);right=right.max(x);
                    }
                }
                if right<=left{continue}
                let cx=(left+right)*0.5;
                let width=((right-left)*0.5).max(self.step);
                for col in 0..n{
                    let dx=((col as f32-self.mid)*self.step-cx).abs()/width;
                    if dx<1. {
                        self.front_extra[row*n+col]=extra*(1.-dx*dx);
                    }
                }
            }
        }
        // A broad muzzle has its own outline on the front drawing. Its
        // protrusion is restricted to that patch, including any nose detail.
        let muzzle=o.ink.iter().filter(|line|{
            let [x,y,u,v]=bounds(line);
            x<0. && u>0. && u-x>0.55 && y>0.6 && v<3.35 && v-y<1.2 && u-x>1.3*(v-y)
        }).max_by_key(|l|l.len());
        let nose=o.ink.iter().map(bounds).find(|a|a[0]<0. && a[2]>0. && a[2]-a[0]<0.44 && a[1]>1. && a[3]-a[1]<0.3);
        let masks:Vec<_>=o.ink.iter().map(bounds).filter(|a|a[3]>3.23 && a[1]>2.5 &&
            (a[2]<0. || a[0]>0.)).collect();
        let mut arm_z=0.;
        let mut arm_centers=vec![0.;n];
        for row in (0..n).rev(){
            if let Some(z)=arms[row]{arm_z=z;}
            arm_centers[row]=arm_z;
        }
        let has_arms=arms.iter().any(Option::is_some);
        let has_ears=ear_width.iter().any(Option::is_some);
        for row in 1..n-1{
            let f=(0.5-(row as f32-self.mid)*self.step/7.65).clamp(0.,1.);
            let u=((f-0.16)*3.).clamp(0.,2.);
            let j=(u as usize).min(1);
            let mix=u-j as f32;
            let gain=1.+o.depth_zones[j]*(1.-mix)+o.depth_zones[j+1]*mix;
            let strip=&mut self.z[row*n..(row+1)*n];
            let peak=strip.iter().copied().fold(0.,f32::max);
            let peak=peak.max(0.0001);
            let (mut center,mut radius,mut total)=(0.,0.,0.);
            for k in row-1..=row+1{
                if let Some((c,d))=spans[k]{
                    let w=if k==row{2.}else{1.};
                    center+=w*c;radius+=w*d;total+=w;
                }
            }
            let scale=if total>0.{
                self.center[row]=center/total;
                (radius/(total*peak)).min(2.2)
            }else{1.};
            let y=(row as f32-self.mid)*self.step;
            let mut limits=(f32::MAX,f32::MIN);
            if let Some(line)=muzzle{
                for pair in line.windows(2){
                    let [x1,y1]=pair[0];let [x2,y2]=pair[1];
                    if (y1>y)!=(y2>y){
                        let x=x1+(x2-x1)*(y-y1)/(y2-y1);
                        limits=(limits.0.min(x),limits.1.max(x));
                    }
                }
            }
            let mut a=0.;let mut weight=0.;
            for k in row.saturating_sub(14)..=(row+14).min(n-1){
                let w=15.-row.abs_diff(k) as f32;
                a+=arm_centers[k]*w;weight+=w;
            }
            let strength=o.profile_strength.unwrap_or(1.).clamp(0.,1.);
            for (col,z) in strip.iter_mut().enumerate(){
                let i=row*n+col;
                let x=(col as f32-self.mid)*self.step;
                let mut local=scale;
                if has_arms && (0.25..0.72).contains(&f){
                    let cutoff=if f>0.61{0.70}else{0.87};
                    let blend=((x.abs()-cutoff)/0.13).clamp(0.,1.)*((f-0.25)/0.1).clamp(0.,1.);
                    self.shift[i]=blend*(a/weight-self.center[row]);
                    local=scale*(1.-blend)+blend;
                }
                if has_ears && masks.iter().any(|m|x>=m[0]-0.08 && x<=m[2]+0.08 && y>=m[1]-0.08){
                    self.shift[i]=-self.center[row];
                    local=0.36;
                }
                *z*=local*gain;
                if snout[row].is_some(){
                    let mut sum=0.;
                    for j in row.saturating_sub(2)..=(row+2).min(n-1){sum+=snout[j].unwrap_or(0.);}
                    let extra=sum/5.;
                    let (left,right)=limits;
                    let width=if right>left{(right-left)*0.5}else{0.4};
                    let cx=if right>left{(left+right)*0.5}else{0.};
                    let u=((x-cx)/width.max(self.step)).abs().min(1.);
                    self.front_extra[i]=self.front_extra[i].max(extra*(1.-u*u).powf(1.3));
                    if let Some([l,b,r,t])=nose{
                        let dx=(2.*x-l-r)/(r-l).max(0.19);
                        let dy=(2.*y-b-t)/(t-b).max(0.19);
                        self.front_extra[i]+=nose_length.min(0.45)*(1.-dx*dx-dy*dy).max(0.).sqrt();
                    }
                }
                self.front_extra[i]*=gain*strength;
                *z=original[i]*gain*(1.-strength)+*z*strength;
                self.shift[i]=(self.center[row]+self.shift[i])*strength;
            }
        }
        self.center.fill(0.);
        if o.profile.is_empty() || o.profile_strength==Some(0.){return}
        // Regularise only connected pixels. A stray finger in the side view
        // must not pull a neighbouring slice of the leg across the model.
        let mut work=self.shift.clone();
        for _ in 0..12{
            for i in n+1..n*n-n-1{
                if !self.inside[i]{continue}
                let mut values=[self.shift[i];5];
                for (k,j) in [i-1,i+1,i-n,i+n].into_iter().enumerate(){
                    if self.inside[j]{values[k]=self.shift[j];}
                }
                values.sort_by(f32::total_cmp);
                let smooth=(values[1]+2.*values[2]+values[3])*0.25;
                let average=values.iter().sum::<f32>()*0.2;
                work[i]=0.5*(smooth+average);
            }
            std::mem::swap(&mut self.shift,&mut work);
        }
        // Limit sharp folds along each limb, without bridging empty space.
        for _ in 0..5{
            for reverse in [false,true]{
                for k in n+1..n*n-n-1{
                    let i=if reverse{n*n-1-k}else{k};
                    if !self.inside[i]{continue}
                    for j in [i+n,i+1]{
                        if !self.inside[j]{continue}
                        let d=self.shift[j]-self.shift[i];
                        let correction=(d-d.clamp(-self.step*1.65,self.step*1.65))*0.5;
                        self.shift[i]+=correction;
                        self.shift[j]-=correction;
                        let max_z=self.z[i].min(self.z[j])+self.step*3.5;
                        self.z[i]=self.z[i].min(max_z);
                        self.z[j]=self.z[j].min(max_z);
                    }
                }
            }
        }
    }
    fn offset(&self,y:f32)->f32{
        let v=(y/self.step+self.mid).clamp(0.,self.n as f32-2.);
        let i=v as usize;
        self.center[i]*(1.-v.fract())+self.center[i+1]*v.fract()
    }
    fn near_rim(&self,x:f32,y:f32)->bool{
        let [u,v]=[x,y].map(|q|(q/self.step+self.mid).round().clamp(2.,self.n as f32-3.) as usize);
        let i=v*self.n+u;
        [i-2,i+2,i-2*self.n,i+2*self.n].iter().any(|&j|!self.inside[j])
    }
    fn depth(&self,x:f32,y:f32)->f32{
        let [u,v]=[x,y].map(|q|(q/self.step+self.mid).clamp(1., self.n as f32-2.));
        let i=v as usize*self.n+u as usize;
        // The outline sits at the base of the protrusion. The depth buffer
        // draws the raised silhouette and masks the hidden edge.
        let front=|j:usize|self.z[j]-self.shift[j]+self.front_extra[j];
        let mix=|j:usize|front(j)+u.fract()*(front(j+1)-front(j));
        mix(i)*(1.-v.fract())+mix(i+self.n)*v.fract()
    }
}

// Projected depth buffer for hiding the far rim and the ink on turned limbs.
const N:usize=512;
struct View{depth:Vec<f32>,cx:f32,cy:f32,scale:f32}
impl View {
    fn pixel(&self,p:V3)->V3{[(p[0]-self.cx)*self.scale+256.,(p[1]-self.cy)*self.scale+256.,p[2]]}
    fn tri(&mut self,a:V3,b:V3,c:V3){
        let [a,b,c]=[a,b,c].map(|p|self.pixel(p));
        let u=sub(b,a);let v=sub(c,a);
        let det=u[0]*v[1]-u[1]*v[0];
        if det.abs()<0.00001{return}
        let range=|j:usize|(a[j].min(b[j]).min(c[j]).ceil() as usize)..=(a[j].max(b[j]).max(c[j]) as usize).min(N-1);
        for y in range(1){for x in range(0){
            let dx=x as f32-a[0];let dy=y as f32-a[1];
            let s=(dx*v[1]-dy*v[0])/det;let t=(dy*u[0]-dx*u[1])/det;
            if s>=-0.001&&t>=-0.001&&s+t<=1.001{
                let d=&mut self.depth[y*N+x];*d=d.min(a[2]+s*u[2]+t*v[2]);
            }
        }}
    }
    fn quad(&mut self,a:V3,b:V3,c:V3,d:V3){self.tri(a,b,c);self.tri(c,d,a);}
    fn visible(&self,p:V3)->bool{
        let [x,y,z]=self.pixel(p);
        let i=y.round().clamp(0.,511.) as usize*N+x.round().clamp(0.,511.) as usize;
        z<=self.depth[i]+3.5/self.scale
    }
}

pub fn render(o:&Object3D,cam:&Camera)->Vec<Stroke>{
    render_view(o,cam,false)
}
pub fn render_view(o:&Object3D,cam:&Camera,wire:bool)->Vec<Stroke>{
    if o.link.is_some(){return crate::solid::build(o).map_or(vec![],|s|s.render(o,cam,wire))}
    if o.template().is_none(){return vec![]}
    // The first image of a movement must look like the next ones: separate volumes are
    // drawn the same way at rest, with the limbs joined to the body.
    if let Some(solid)=crate::solid::build(o){return solid.render(o,cam,wire)}
    let (contours,joined)=joined_contours(&o.ink);
    // Keep an untouched front view vector-exact, even for very fine pen marks.
    if !wire && o.rot==[0.;3] && o.joints.iter().all(|j|*j==[0.;3]) {
        let g=o.global(cam);
        return contours.iter().map(|line|Stroke{
            pts:line.iter().filter_map(|p|cam.project(g.apply([p[0],p[1],0.]))).collect(),
            color:o.color,width:o.width
        }).collect()
    }
    // For poses parallel to the paper keep the exact strokes, including
    // clipping overlaps before subdividing long segments across joints.
    if !wire && o.anatomy.active() && o.rot[0]==0. && o.rot[1]==0. &&
        o.joints.iter().all(|j|j[0]==0. && j[1]==0.) {
        let rig=Rig::new(o,cam);
        return contours.iter().map(|line|{
            let mut pts=vec![];
            for seg in line.windows(2){
                let [x,y]=seg[0];
                let dx=seg[1][0]-x;let dy=seg[1][1]-y;
                let n=((dx.hypot(dy)/0.07).ceil() as usize).max(1);
                for i in 0..=n{
                    if i==0 && !pts.is_empty(){continue}
                    let f=i as f32/n as f32;
                    let a=x+dx*f;let b=y+dy*f;
                    if let Some(p)=cam.project(rig.skin(a,b).apply([a,b,0.])){pts.push(p);}
                }
            }
            Stroke{pts,color:o.color,width:o.width}
        }).collect()
    }
    let mut grid=Relief::new(&o.ink,o.roundness);
    grid.apply_profile(o);
    let rig=Rig::new(o,cam);
    let n=grid.n;
    let project=|p:V3|{let [x,y]=cam.project(p).unwrap_or(o.pos);[x,y,p[2]]};
    let mut surface=vec![[[0.;3];2];n*n];
    let mut lo=[f32::MAX;2];let mut hi=[f32::MIN;2];
    for i in 0..n*n{
        if !grid.inside[i]{continue}
        let x=(i%n) as f32-grid.mid;let y=(i/n) as f32-grid.mid;
        let (x,y)=(x*grid.step,y*grid.step);
        let skin=rig.skin(x,y);
        surface[i]=[-grid.z[i]-grid.front_extra[i],grid.z[i]].map(|z|project(skin.apply([x,y,z+grid.center[i/n]+grid.shift[i]])));
        for p in surface[i]{for k in 0..2{lo[k]=lo[k].min(p[k]);hi[k]=hi[k].max(p[k]);}}
    }
    let mut view=View{cx:(lo[0]+hi[0])*0.5,cy:(lo[1]+hi[1])*0.5,
        scale:500./(hi[0]-lo[0]).max(hi[1]-lo[1]).max(1.),depth:vec![f32::INFINITY;N*N]};
    let cell=|i:usize|grid.inside[i]&&grid.inside[i+1]&&grid.inside[i+n]&&grid.inside[i+n+1];

    for i in n..n*n-2*n{
        if !cell(i){continue}
        let ids=[i,i+1,i+1+n,i+n];
        for k in 0..2{
            let [a,b,c,d]=ids.map(|j|surface[j][k]);view.quad(a,b,c,d);
        }
        for (k,j) in [i-n,i+1,i+n,i-1].into_iter().enumerate(){
            if cell(j){continue}
            let a=ids[k];let b=ids[(k+1)%4];
            view.quad(surface[a][0],surface[b][0],surface[b][1],surface[a][1]);

        }
    }
    let mut out=vec![];
    if wire {
        // Sample every sixth grid line for a legible view at screen scale.
        for i in n..n*n-n-1 {
            if !cell(i){continue}
            for (show,j) in [((i/n)%6==0,i+1),((i%n)%6==0,i+n),((i%n)%6==(i/n)%6,i+n+1)]{
                if !show{continue}
                for k in 0..2{
                    let a=surface[i][k];let b=surface[j][k];
                    if view.visible(a)&&view.visible(b){
                        out.push(Stroke{pts:vec![[a[0],a[1]],[b[0],b[1]]],color:[112,159,186,255],width:0.65});
                    }
                }
            }
        }
    }
    let mut add_line=|pts:Vec<V3>,width:f32|{
        let points:Vec<_>=pts.into_iter().map(|p|([p[0],p[1]],view.visible(p))).collect();
        push_runs(&mut out,&points,false,o.color,width);
    };
    for (index,line) in o.ink.iter().enumerate(){
        // The depth buffer already traces the outer surface of fused pieces.
        if joined[index]{continue}
        let mut points=vec![];
        // Scraps left at the corners of the outline are not details.
        let mut rimmed=false;
        let scrap=|p:&Vec<V3>|p.windows(2).map(|w|(w[1][0]-w[0][0]).hypot(w[1][1]-w[0][1])).sum::<f32>()<0.16*o.size;
        for seg in line.windows(2){
            let a=seg[0];let b=seg[1];
            let count=(((a[0]-b[0]).hypot(a[1]-b[1])/grid.step).ceil() as usize).max(1);
            for j in 0..=count{
                let f=j as f32/count as f32;
                let [x,y]=[0,1].map(|k|a[k]+(b[k]-a[k])*f);
                let z=grid.depth(x,y);
                // The projected silhouette already supplies the outside line.
                // Keep only ink inside the outline to avoid a seam around the volume.
                if grid.near_rim(x,y) {
                    rimmed=true;
                    if points.len()>1&&!scrap(&points){add_line(std::mem::take(&mut points),o.width);}
                    points.clear();
                } else {
                    points.push(project(rig.skin(x,y).apply([x,y,grid.offset(y)-z])));
                }
            }
        }
        if !(rimmed&&scrap(&points)){add_line(points,o.width);}
    }
    // Trace the projected surface as closed chains of pixel edges, including
    // cutouts between legs. A small moving average suppresses grid stair steps.
    for inner in [false,true] {
    let mut next=vec![0usize;N*N];
    let mut incoming=vec![false;N*N];
    let mut starts=Vec::new();
    for i in N+1..N*N-N-1{
        if !view.depth[i].is_finite(){continue}
        let ids=[i,i+1,i+1+N,i+N];
        for (k,j) in [i-N,i+1,i+N,i-1].into_iter().enumerate(){
            if view.depth[j].is_finite()==inner && view.depth[j]-view.depth[i]>12./view.scale{
                incoming[ids[(k+1)%4]]=true;
                next[ids[k]]=ids[(k+1)%4];
                starts.push(ids[k]);
            }
        }
    }
    // If two contours touch at a pixel they can share the same exit.
    // Begin with every remaining open chain before walking closed loops.
    incoming.fill(false);
    for &i in &starts {incoming[next[i]]=true;}
    starts.sort_by_key(|&j|incoming[j]);
    for start in starts{
        if next[start]==0{continue}
        let mut path=vec![];
        let mut i=start;
        while next[i]!=0 {
            path.push([(i%N) as f32,(i/N) as f32]);
            let j=next[i];next[i]=0;i=j;
        }
        let l=path.len();
        if l < (if inner {16}else if i==start {12}else{2}) {continue}
        let mut pts=vec![];
        for j in (0..l).step_by(2){
            let xy=[0,1].map(|k|(0..5).map(|d|path[if i==start{(j+l+d-2)%l}else{(j+d).saturating_sub(2).min(l-1)}][k]).sum::<f32>()*0.2-256.5);
            pts.push([view.cx+xy[0]/view.scale,view.cy+xy[1]/view.scale]);
        }
        if i==start{pts.push(pts[0]);}
        out.push(Stroke{pts,color:o.color,width:o.width*0.89});
    }
    }
    out
}

#[test]
fn narrow_limbs_and_broad_torso_have_curved_profiles(){
    let grid=Relief::new(&vec![vec![[-1.,-3.],[1.,-3.],[1.,3.],[-1.,3.],[-1.,-3.]],
        vec![[1.5,-2.],[2.3,-2.],[2.3,2.],[1.5,2.],[1.5,-2.]]],0.65);
    let center=grid.depth(0.,0.);
    let side=grid.depth(0.75,0.);
    assert!(center>0.85 && side>0.45 && side<center*0.8);
    assert!(grid.depth(1.9,0.)<center*0.55);
    assert!((side-grid.depth(-0.75,0.)).abs()<0.03);
}

#[test]
fn beak_is_local_to_the_front_of_the_face(){
    let [face,side]=crate::sketch::owl();
    let mut owl=crate::sketch::fit(&face).unwrap();
    owl.profile=side;
    let mut grid=Relief::new(&owl.ink,owl.roundness);
    grid.apply_profile(&owl);
    let tip=grid.front_extra.iter().copied().fold(0.,f32::max);
    assert!(tip>0.75);
    for (i,&height) in grid.front_extra.iter().enumerate(){
        let x=(i%grid.n) as f32-grid.mid;
        if x.abs()*grid.step>0.4 {assert_eq!(height,0.);}
    }
    // A profile with the projection removed should leave the cheeks unchanged.
    owl.profile[0].remove(5);
    let mut plain=Relief::new(&owl.ink,owl.roundness);
    plain.apply_profile(&owl);
    let y=(158.5-124.)*7.65/275.;
    for x in [-1.,1.]{
        // Removing the tip also shifts the profile bounding-box origin.
        let cheek=grid.offset(y)-grid.offset(2.)-grid.depth(x,y);
        let reference=plain.offset(y)-plain.offset(2.)-plain.depth(x,y);
        assert!((cheek-reference).abs()<0.1);
    }
}

/// One closed outline inflated on its own (bodies with a neck, a tail...). The rim
/// is pulled onto the drawn line so that it stays smooth.
pub(crate) fn puff(poly:&[[f32;2]],round:f32)->(Vec<V3>,Vec<[u32;3]>){
    let b=poly.iter().fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],|b,p|[b[0].min(p[0]),b[1].min(p[1]),b[2].max(p[0]),b[3].max(p[1])]);
    let c=[(b[0]+b[2])*0.5,(b[1]+b[3])*0.5];
    let mut line:Vec<[f32;2]>=poly.iter().map(|p|[p[0]-c[0],p[1]-c[1]]).collect();
    line.push(line[0]);
    let g=Relief::new(&vec![line.clone()],round);
    let n=g.n;
    let (mut v,mut t)=(vec![],vec![]);
    let mut ids=vec![[0u32;2];n*n];
    for i in 0..n*n{
        if !g.inside[i]{continue}
        let mut p=[((i%n) as f32-g.mid)*g.step,((i/n) as f32-g.mid)*g.step];
        let rim=g.z[i]==0.;
        if rim{
            p=line.windows(2).map(|w|{
                let d=[w[1][0]-w[0][0],w[1][1]-w[0][1]];
                let f=(((p[0]-w[0][0])*d[0]+(p[1]-w[0][1])*d[1])/(d[0]*d[0]+d[1]*d[1]).max(1e-9)).clamp(0.,1.);
                [w[0][0]+d[0]*f,w[0][1]+d[1]*f]
            }).min_by(|a,b|(a[0]-p[0]).hypot(a[1]-p[1]).total_cmp(&(b[0]-p[0]).hypot(b[1]-p[1]))).unwrap();
        }
        for k in 0..2{
            if k==1&&rim{ids[i][1]=ids[i][0];continue}
            ids[i][k]=v.len() as u32;
            v.push([p[0]+c[0],p[1]+c[1],if k==0{-g.z[i]}else{g.z[i]}]);
        }
    }
    for i in n..n*n-n-1{
        let q=[i,i+1,i+1+n,i+n];
        if q.iter().any(|&j|!g.inside[j]){continue}
        for k in 0..2{
            let [a,b,c,d]=q.map(|j|ids[j][k]);
            if k==0{t.push([a,c,b]);t.push([a,d,c]);}else{t.push([a,b,c]);t.push([a,c,d]);}
        }
    }
    (v,t)
}

// Same two surface sheets as the preview, joined at their common rim.
pub fn reference_mesh(o:&Object3D)->(Vec<V3>,Vec<u32>){
    if let Some(solid)=crate::solid::build(o){
        let (mut vertices,mut indices)=(vec![],vec![]);
        for p in &solid.parts{
            let base=vertices.len() as u32;
            vertices.extend(p.verts.iter().map(|v|[v[0]*o.stretch[0],v[1]*o.stretch[1],v[2]*o.stretch[2]]));
            // Outward faces, whichever way the outline was drawn.
            let volume:f32=p.tris.iter().map(|t|{let [a,b,c]=t.map(|i|p.verts[i as usize]);dot(a,cross(b,c))}).sum();
            for t in &p.tris{indices.extend((if volume>0.{*t}else{[t[0],t[2],t[1]]}).map(|i|i+base));}
        }
        return (vertices,indices)
    }
    if o.link.is_some(){return (vec![],vec![])}
    let (vertices,indices)=relief_mesh(o);
    (vertices.into_iter().map(|v|[v[0]*o.stretch[0],v[1]*o.stretch[1],v[2]*o.stretch[2]]).collect(),indices)
}
/// Points of a relief on the sheet (with their depth), in the current pose.
pub fn relief_pose(o:&Object3D,cam:&Camera,vertices:&[V3])->Vec<V3>{
    let rig=Rig::new(o,cam);
    vertices.iter().map(|v|{
        let p=rig.skin(v[0],v[1]).apply(*v);
        let [x,y]=cam.project(p).unwrap_or(o.pos);
        [x,y,p[2]]
    }).collect()
}
/// The same points where the untouched drawing puts them, whatever their depth.
pub fn paper_pose(o:&Object3D,cam:&Camera,vertices:&[V3])->Vec<V3>{
    let still=o.joints.iter().all(|j|*j==[0.;3]);
    let g=o.global(cam);
    let rig=(!still).then(||Rig::new(o,cam));
    vertices.iter().map(|v|{
        let a=rig.as_ref().map_or(g,|r|r.skin(v[0],v[1]));
        let [x,y]=cam.project(a.apply([v[0],v[1],0.])).unwrap_or(o.pos);
        [x,y,a.apply(*v)[2]]
    }).collect()
}
/// The relief itself, before the object is stretched.
pub fn relief_mesh(o:&Object3D)->(Vec<V3>,Vec<u32>){
    let mut grid=Relief::new(&o.ink,o.roundness);
    grid.apply_profile(o);
    let n=grid.n;
    let mut ids=vec![[0u32;2];n*n];
    let mut vertices=Vec::new();
    let mut indices=Vec::new();
    for i in 0..n*n{
        if !grid.inside[i]{continue}
        let x=((i%n) as f32-grid.mid)*grid.step;
        let y=((i/n) as f32-grid.mid)*grid.step;
        for (k,h) in [-grid.z[i]-grid.front_extra[i],grid.z[i]].into_iter().enumerate(){
            if k==1 && grid.z[i]==0. && grid.front_extra[i]==0. {
                ids[i][1]=ids[i][0];
                continue
            }
            ids[i][k]=vertices.len() as u32;
            vertices.push([x,y,grid.center[i/n]+grid.shift[i]+h]);
        }
    }
    for i in n..n*n-n-1 {
        let corners=[i,i+1,i+1+n,i+n];
        if corners.iter().any(|&j|!grid.inside[j]){continue}
        for k in 0..2{
            let [a,b,c,d]=corners.map(|j|ids[j][k]);
            indices.extend(if k==0{[a,c,b,a,d,c]}else{[a,b,c,a,c,d]});
        }
    }
    (vertices,indices)
}

// Two closed parts that cross share a silhouette. Closed details wholly
// inside another part (eyes, panels, etc.) and open pen marks stay intact.
fn joined_contours(lines:&Lines)->(Lines,Vec<bool>){
    let mut neighbours=vec![Vec::<usize>::new();lines.len()];
    let closed=|line:&Vec<[f32;2]>|line.len()>=4 && line.first()==line.last();
    let inside=|p:[f32;2],line:&Vec<[f32;2]>|{
        let mut odd=false;
        for pair in line.windows(2){
            let [x,y]=pair[0];let [u,v]=pair[1];
            if (y>p[1])!=(v>p[1]) && p[0]<x+(p[1]-y)*(u-x)/(v-y){odd=!odd;}
        }
        odd
    };
    let cross=|[x,y]:[f32;2],[u,v]:[f32;2]|x*v-y*u;
    let delta=|a:[f32;2],b:[f32;2]|[a[0]-b[0],a[1]-b[1]];
    let intersection=|a:&[[f32;2]],b:&[[f32;2]]|{
        let d=delta(a[1],a[0]);let e=delta(b[1],b[0]);
        let den=cross(d,e);
        if den.abs()<1e-8{return None}
        let diff=delta(b[0],a[0]);
        let t=cross(diff,e)/den;
        let s=cross(diff,d)/den;
        ((-0.00001..=1.00001).contains(&s)&&(-0.00001..=1.00001).contains(&t)).then_some(t.clamp(0.,1.))
    };
    let at=|seg:&[[f32;2]],f:f32|[0,1].map(|k|seg[0][k]+(seg[1][k]-seg[0][k])*f);
    let bounds:Vec<_>=lines.iter().map(|line|line.iter().fold([f32::MAX,f32::MAX,f32::MIN,f32::MIN],
        |b,p|[b[0].min(p[0]),b[1].min(p[1]),b[2].max(p[0]),b[3].max(p[1])])).collect();
    for (i,line) in lines.iter().enumerate().filter(|(_,l)|closed(l)){
        for j in 0..i{
            if !closed(&lines[j]){continue}
            let a=bounds[i];let b=bounds[j];
            if a[2]<=b[0]||a[0]>=b[2]||a[3]<=b[1]||a[1]>=b[3]{continue}
            let crosses=line.windows(2).any(|s|lines[j].windows(2).any(|t|intersection(s,t).is_some()));
            if !crosses{continue}
            // A mere tangent or a nested contour isn't a joint.
            let straddles=|u:usize,v:usize|{
                let mut hit=false;let mut miss=false;
                for seg in lines[u].windows(2){
                    for f in [0.,0.5]{
                        if inside(at(seg,f),&lines[v]){hit=true}else{miss=true}
                        if hit&&miss{return true}
                    }
                }
                false
            };
            if straddles(i,j)||straddles(j,i){
                neighbours[i].push(j);neighbours[j].push(i);
            }
        }
    }
    let mut out=vec![];
    for (i,line) in lines.iter().enumerate(){
        if neighbours[i].is_empty(){out.push(line.clone());continue}
        let mut run=vec![];
        for seg in line.windows(2){
            let mut cuts=vec![0.,1.];
            for &j in &neighbours[i]{
                cuts.extend(lines[j].windows(2).filter_map(|s|intersection(seg,s)));
            }
            cuts.sort_by(f32::total_cmp);
            for pair in cuts.windows(2){
                if pair[1]-pair[0]<0.00001{continue}
                let p=at(seg,(pair[0]+pair[1])*0.5);
                if neighbours[i].iter().any(|&j|inside(p,&lines[j])){
                    if run.len()>1{out.push(std::mem::take(&mut run));}
                }else{
                    if run.is_empty(){run.push(at(seg,pair[0]));}
                    run.push(at(seg,pair[1]));
                }
            }
        }
        if run.len()>1{out.push(run);}
    }
    (out,neighbours.iter().map(|v|!v.is_empty()).collect())
}

#[test]
fn robot_joints_hide_overlapping_caps(){
    let lines=crate::anatomy::lantern();
    let mut o=crate::sketch::fit(&lines).unwrap();
    o.anatomy=crate::anatomy::Anatomy::preset(1).normalized(&lines);
    let (front,joined)=joined_contours(&o.ink);
    for i in [0,4,7,8,9,10,11,12,13,14,15]{assert!(joined[i],"part {i}");}
    for i in [1,2,3,5,6]{assert!(front.contains(&o.ink[i]));}
    let mut sheet=image::RgbaImage::new(1200,520);
    for i in 0..3{
        o.rot[0]=[ -0.44, 0.8, -0.35 ][i];
        o.size=61.;
        o.width=3.0;
        if i==2{o.set_joint(4,[0.,0.,0.72]);o.set_joint(6,[0.,0.,0.55]);o.set_joint(10,[0.,0.,0.34]);}
        let d=crate::model::Drawing{strokes:vec![],objects:vec![o.clone()]};
        let tile=crate::export::render_image(&d,&Camera::default(),960);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,280,10,400,520).to_image(),i as i64*400,0);
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/joints.png").unwrap();
}

#[test]
fn separate_profile_parts(){
    fn oval(x:f32,y:f32,w:f32,h:f32)->Vec<[f32;2]>{
        (0..=60).map(|i|{
            let a=i as f32/60.*std::f32::consts::TAU;
            [x+w*a.cos(),y+h*a.sin()]
        }).collect()
    }
    use crate::anatomy::tube;
    let mut face=vec![oval(250.,128.,86.,85.),oval(138.,47.,54.,43.),oval(353.,49.,54.,41.),
        oval(252.,174.,73.,36.),oval(203.,123.,6.,4.),oval(296.,123.,6.,4.),oval(254.,166.,10.,5.),
        vec![[225.,186.],[246.,194.],[268.,187.]],
        vec![[250.,209.],[283.,217.],[317.,301.],[340.,390.],[330.,438.],[307.,465.],[260.,477.],[212.,470.],[178.,439.],[168.,398.],[198.,259.],[221.,220.],[250.,209.]]];
    for s in [-1.,1.]{
        let p=|x:f32,y:f32|[250.+x*s,y];
        face.push(tube(&[p(40.,225.),p(65.,230.),p(93.,297.),p(119.,447.)],15.));
        face.push(tube(&[p(48.,466.),p(51.,679.)],16.));
        face.push(oval(250.+s*66.,712.,62.,41.));
        for (x,y) in [(176.,424.),(187.,476.),(160.,518.),(99.,512.)]{
            face.push(tube(&[p(121.,447.),p(x,y)],13.));
        }
    }
    let mut o=crate::sketch::fit(&face).unwrap();
    o.profile=vec![oval(249.,128.,86.,85.),oval(241.,45.,14.,40.),oval(330.,177.,85.,37.),oval(433.,179.,18.,7.),
        face[8].clone(),tube(&[[244.,455.],[250.,704.]],16.),oval(294.,714.,70.,42.),
        tube(&[[230.,229.],[232.,315.],[249.,365.],[290.,394.],[391.,422.]],15.)];
    for (x,y) in [(435.,372.),(451.,415.),(438.,452.)]{o.profile.push(tube(&[[391.,422.],[x,y]],13.));}
    let mut grid=Relief::new(&o.ink,o.roundness);
    grid.apply_profile(&o);
    let at=|x:f32,y:f32|grid.offset(y)-grid.depth(x,y);
    assert!(at(1.25,-0.73)<at(0.,-0.73)-0.25,"hand must project beyond the belly");
    assert!(at(0.,2.15)<at(0.55,2.15)-0.42,"muzzle must stay local");
    assert!(grid.depth(1.04,3.35)<0.35,"ear should stay thin");
    let mut sheet=image::RgbaImage::new(1200,540);
    for (i,yaw) in [0.,-0.65,-1.44].into_iter().enumerate(){
        o.rot[0]=yaw;
        o.size=63.;
        o.width=2.;
        let d=crate::model::Drawing{strokes:vec![],objects:vec![o.clone()]};
        let tile=crate::export::render_image(&d,&Camera::default(),960);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,280,0,400,540).to_image(),i as i64*400,0);
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/profile-parts.png").unwrap();
}

#[test]
fn isolated_side_spike_does_not_drag_leg_and_can_be_disabled(){
    let mut o=crate::sketch::fit(&crate::anatomy::lantern()).unwrap();
    o.profile=vec![vec![[100.,0.],[155.,0.],[155.,236.],[280.,237.],[155.,238.],[155.,300.],[100.,300.],[100.,0.]]];
    let mut g=Relief::new(&o.ink,o.roundness);
    g.apply_profile(&o);
    for i in g.n..g.n*g.n{
        if g.inside[i] && g.inside[i-g.n]{
            assert!((g.shift[i]-g.shift[i-g.n]).abs()<g.step*2.);
        }
    }
    o.profile_strength=Some(0.);
    let disabled=reference_mesh(&o);
    o.profile.clear();
    let automatic=reference_mesh(&o);
    assert!(disabled==automatic);
}
