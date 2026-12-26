// packcheck - random operations on an inventory (world/gamerules, as the games have it): nothing is ever doubled or lost, nothing overlaps or sticks out of its
// grid, and an answer of no has changed nothing. Run by tools/check-pack.sh.

use gamerules_rs::pack::*; use gamerules_rs::things::*;
fn rnd(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s>>8}
fn neat(l:&[Entry]){for (i,e) in l.iter().enumerate(){assert!(e.count>0&&e.count<=stack(e.item));
  assert!(e.place<INSIDE+PLACES,"deeper than one level {:?}",(e.item,e.place,e.x,e.y));
  let (w,h)=shape(e.item,e.turned);
  if e.place<INSIDE{assert!(e.place<PLACES&&e.x==0&&e.y==0&&!e.turned&&(e.place==0||slot(e.item)==kind(e.place)));}
  else{let (gw,gh)=grid_of(l,e.place);assert!(e.x+w<=gw&&e.y+h<=gh,"out {:?}",(e.item,e.place,e.x,e.y));if e.place<INSIDE+PLACES{assert!(!filled(l,e.place))}}
  for f in &l[i+1..]{if f.place==e.place{assert!(e.place>=INSIDE,"two in {}",e.place);let(a,b)=shape(f.item,f.turned);assert!(e.x+w<=f.x||f.x+a<=e.x||e.y+h<=f.y||f.y+b<=e.y,"overlap");}}}}
fn tot(l:&[Entry],g:&[Vec<Entry>])->Vec<u64>{(0..80u8).map(|k|count(l,k)+g.iter().map(|v|count(v,k)).sum::<u64>()).collect()}
// A garment at the first cell of a grid has no room that anything can be put in: there is no deeper nesting. (Chance does not reach this case.)
fn nested(){let mut l:Vec<Entry>=vec![];assert!(add(&mut l,42,1)==1);let i=at(&l,HANDS,0,0).unwrap();assert!(shift(&mut l,i,1,BACK,0,0,false));
  assert!(add(&mut l,49,1)==1&&add(&mut l,1,1)==1&&at(&l,BACK+INSIDE,0,0).is_some());let c=(0..l.len()).find(|&i|l[i].item==1).unwrap();
  let deeper=INSIDE+BACK+INSIDE;assert!(grid_of(&l,deeper)==(0,0),"a room inside a room");assert!(!shift(&mut l,c,1,deeper,0,0,false),"moved into a room inside a room");neat(&l);}
fn main(){nested();let mut s=88172645463325252u64;let mut l:Vec<Entry>=vec![];let mut g:Vec<Vec<Entry>>=vec![];let mut ok=[0u32;6];
 for step in 0..400000u32{let k=(rnd(&mut s)%6) as usize;let b=tot(&l,&g);let mut want=b.clone();
  let i=(rnd(&mut s)%(l.len() as u64+1)) as usize;
  let place=match rnd(&mut s)%5{0|1=>rnd(&mut s)%11,2|3=>16+rnd(&mut s)%11,_=>32+rnd(&mut s)%11} as u8;let (x,y,t)=if place<16{(0,0,false)}else{((rnd(&mut s)%8) as u8,(rnd(&mut s)%9) as u8,rnd(&mut s)%2==0)};
  let before=l.clone();let mut no=false;
  match k{0=>{let it=(rnd(&mut s)%80) as u8;let n=(rnd(&mut s)%30) as u16;let a=add(&mut l,it,n);want[it as usize]+=a as u64;if a>0{ok[0]+=1}else{no=true}}
   1=>{if i<l.len(){let it=l[i].item;let n=(rnd(&mut s)%30) as u16;let a=take(&mut l,i,n);want[it as usize]-=a as u64;if a>0{ok[1]+=1}}}
   2=>{let it=(rnd(&mut s)%80) as u8;let n=(rnd(&mut s)%9) as u16;let a=spend(&mut l,it,n);want[it as usize]-=a as u64;if a>0{ok[2]+=1}}
   3=>{let n=if i<l.len()&&rnd(&mut s)%3>0{l[i].count}else{(rnd(&mut s)%30) as u16};if shift(&mut l,i,n,place,x,y,t){ok[3]+=1}else{no=true}}
   4=>{if g.len()<12{let p=part(&mut l,i);if p.len()>0{ok[4]+=1;neat(&p);g.push(p)}else{no=true}}}
   _=>{if g.len()>0{let j=(rnd(&mut s)%(g.len() as u64)) as usize;let p=if rnd(&mut s)%2==0{slot(g[j][0].item)}else{place};if join(&mut l,&g[j],p,if p<16{0}else{x},if p<16{0}else{y},p>=16&&t){ok[5]+=1;g.swap_remove(j);}else{no=true}}}}
  if no{assert!(before.len()==l.len()&&before.iter().zip(&l).all(|(a,b)|(a.item,a.count,a.place,a.x,a.y,a.turned)==(b.item,b.count,b.place,b.x,b.y,b.turned)))}
  neat(&l);assert!(tot(&l,&g)==want,"count op {} step {}",k,step);}
 println!("PASS 400000 operations, done {:?}, {} entries at the end",ok,l.len());}
