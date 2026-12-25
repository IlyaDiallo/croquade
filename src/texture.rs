//! Patterns taken from a picture: a small image with few colours, laid on the shapes of a
//! model by the bucket. It is kept as text in the model's file, whatever becomes of the
//! picture it comes from.
use image::RgbaImage;
use serde::{Deserialize,Deserializer,Serialize,Serializer};

/// Longest side of a pattern, in pixels, and its number of colours.
const SIDE:u32=96;
const COLORS:usize=32;
/// How many patterns a model can carry.
pub const MOST:usize=16;

fn write_pix<S:Serializer>(v:&[u8],s:S)->Result<S::Ok,S::Error>{
    s.collect_str(&v.iter().map(|&c|(b'0'+c.min(63)) as char).collect::<String>())
}
fn read_pix<'a,D:Deserializer<'a>>(d:D)->Result<Vec<u8>,D::Error>{
    Ok(String::deserialize(d)?.bytes().map(|b|b.saturating_sub(b'0')).collect())
}
fn one()->f32{1.}

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Texture{
    pub w:u16,
    pub h:u16,
    /// Top left corner and width in model units: the pattern lies where it was on the picture.
    pub at:[f32;2],
    pub size:f32,
    /// Enlargement chosen by the person.
    #[serde(default="one")]
    pub scale:f32,
    pub colors:Vec<[u8;3]>,
    #[serde(serialize_with="write_pix",deserialize_with="read_pix")]
    pub pix:Vec<u8>,
}

impl Texture{
    pub fn new(img:&RgbaImage,at:[f32;2],size:f32)->Self{
        let k=(SIDE as f32/img.width().max(img.height()) as f32).min(1.);
        let (w,h)=(((img.width() as f32*k).round() as u32).max(1),((img.height() as f32*k).round() as u32).max(1));
        let small=image::imageops::resize(img,w,h,image::imageops::FilterType::Triangle);
        // What is transparent shows the paper.
        let all:Vec<[f32;3]>=small.pixels().map(|p|{let a=p.0[3] as f32/255.;[0,1,2].map(|k|p.0[k] as f32*a+255.*(1.-a))}).collect();
        let colors=palette(&all);
        let pix=all.iter().map(|c|nearest(&colors,*c)).collect();
        Self{w:w as u16,h:h as u16,at,size,scale:1.,colors,pix}
    }
    /// Read from a file: everything must be in place.
    pub fn valid(&self)->bool{
        self.w>0&&self.h>0&&!self.colors.is_empty()&&self.size>0.&&self.scale>0.
            &&self.pix.len()==self.w as usize*self.h as usize&&self.pix.iter().all(|&p|(p as usize)<self.colors.len())
    }
    pub fn pixel(&self,x:usize,y:usize)->[u8;3]{self.colors[self.pix[y*self.w as usize+x] as usize]}
    /// The colour of the whole, seen from afar.
    pub fn mean(&self)->[u8;4]{
        let n=self.pix.len() as f32;
        let s=self.pix.iter().fold([0.;3],|s,&p|{let c=self.colors[p as usize];[0,1,2].map(|k|s[k]+c[k] as f32)});
        let [r,g,b]=s.map(|v|(v/n).round() as u8);
        [r,g,b,255]
    }
    /// Colour at a place of the model, averaged over a square of this width. The pattern
    /// repeats in mirrors, so that its edges never show.
    pub fn at(&self,p:[f32;2],width:f32)->[u8;4]{
        let (w,h)=(self.w as f32,self.h as f32);
        let unit=self.size*self.scale/w;
        let middle=[self.at[0]+self.size*0.5,self.at[1]-self.size*h/w*0.5];
        let (x,y)=((p[0]-middle[0])/unit+w*0.5,(middle[1]-p[1])/unit+h*0.5);
        let fold=|v:f32,n:f32|{let m=v.rem_euclid(2.*n);(if m<n{m}else{2.*n-m-0.001}).clamp(0.,n-1.) as usize};
        let step=width/unit;
        let n=(step.ceil() as usize).clamp(1,4);
        let mut s=[0f32;3];
        for i in 0..n{for j in 0..n{
            let o=|k:usize|((k as f32+0.5)/n as f32-0.5)*step;
            let c=self.pixel(fold(x+o(i),w),fold(y+o(j),h));
            for k in 0..3{s[k]+=c[k] as f32;}
        }}
        let c=self.colors[nearest(&self.colors,s.map(|v|v/(n*n) as f32)) as usize];
        [c[0],c[1],c[2],255]
    }
    /// The model is measured differently: the pattern stays where it is.
    pub fn moved(&mut self,k:f32,f:impl Fn([f32;2])->[f32;2]){self.at=f(self.at);self.size*=k;}
}

fn nearest(colors:&[[u8;3]],c:[f32;3])->u8{
    let far=|q:&[u8;3]|(0..3).map(|k|(q[k] as f32-c[k]).powi(2)).sum::<f32>();
    (0..colors.len()).min_by(|&a,&b|far(&colors[a]).total_cmp(&far(&colors[b]))).unwrap_or(0) as u8
}
/// The few colours that tell the most about a picture.
fn palette(all:&[[f32;3]])->Vec<[u8;3]>{
    let spread=|b:&Vec<[f32;3]>|(0..3).map(|k|{
        let m=b.iter().map(|c|c[k]).sum::<f32>()/b.len() as f32;
        (k,b.iter().map(|c|(c[k]-m).powi(2)).sum::<f32>())
    }).max_by(|a,b|a.1.total_cmp(&b.1)).unwrap();
    let mut boxes=vec![all.to_vec()];
    while boxes.len()<COLORS{
        let (i,(k,v))=boxes.iter().map(&spread).enumerate().max_by(|a,b|a.1.1.total_cmp(&b.1.1)).unwrap();
        if v<30.||boxes[i].len()<2{break}
        let mut b=boxes.swap_remove(i);
        let m=b.iter().map(|c|c[k]).sum::<f32>()/b.len() as f32;
        b.sort_by(|a,b|a[k].total_cmp(&b[k]));
        let cut=b.partition_point(|c|c[k]<m).clamp(1,b.len()-1);
        let rest=b.split_off(cut);
        boxes.push(b);boxes.push(rest);
    }
    let mut colors:Vec<[u8;3]>=boxes.iter().map(|b|[0,1,2].map(|k|(b.iter().map(|c|c[k]).sum::<f32>()/b.len() as f32).round() as u8)).collect();
    colors.sort_unstable();colors.dedup();
    colors
}
