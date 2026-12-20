// Axis y follows the direction of tension. Loading reduces the crimp.
fn tension()->f32 {return .5-.5*cos(1.68*T());}

fn junction(p:vec3f)->vec2f {
    let t=tension();
    let q=vec3f(p.x+.032*sin(3.*p.y),p.y+.062*t,p.z);
    let tile=clamp(round(q.xz/.283),vec2f(-2.,-1.),vec2f(2.,1.));
    let uv=q.xz-.283*tile;
    let y=.122*tile.x+.063*cos(tile.x*3.+tile.y);
    let tip=vec3f(uv.x,q.y-y,uv.y);
    let red=sd_cone_cap(tip,vec3f(0.,-.23,0.),vec3f(0.,.39,0.),.048,.135);
    let trunk=sd_cyl_y(tip-vec3f(0.,.686,0.),.388,.135);
    let muscle=max(smin(red,trunk,.04),p.y-.926);
    let taper=.69+.31*smoothstep(-.93,.11,p.y);
    let bundle=vec2f(q.x/taper,q.z);
    let lane=clamp(round(bundle/.1415),vec2f(-4.,-2.),vec2f(4.,2.));
    let end=.061*lane.x+.166+.041*sin(3.*lane.x+lane.y);
    let local=bundle-.1415*lane;
    let collagen=max(length(local)-.068,max(q.y-end,-p.y-.972));
    let gap=.022-muscle;
    var h=U2(vec2f(muscle,1.),vec2f(max(collagen,gap),2.));
    let cuff=max(abs(muscle-.009)-.009,max(q.y-y-.168,-.38-q.y+y));
    h=U2(h,vec2f(cuff,3.));
    return vec2f(.62*h.x,h.y);
}

fn fascicles(p:vec3f)->vec2f {
    let t=tension();
    let q=vec3f(rot(.225*p.y)*p.xz,p.y/(1.+.026*t));
    let r=length(q.xy);
    let a=atan2(q.y,q.x+.00001);
    let angle=round(a*.95493)*1.047198;
    let local=rot(-angle)*q.xy-vec2f(.409,0.);
    let height=.469+.39*(.5+.5*cos(angle*2.+1.));
    let outer=max(length(local)-.187,q.z-height);
    let central=max(r-.192,q.z-1.);
    let group=max(min(outer,central),-q.z-.906);
    let coat=max(abs(r-.639)-.041,max(q.z+.16+.44*q.y,-q.z-.923));
    let septa=max(r-.604,max(-q.z-.898,q.z+.045+.168*q.y));
    let web=max(septa,-group);
    var h=U2(vec2f(group,1.),vec2f(coat,2.));
    h=U2(h,vec2f(web,3.));
    let blood=sd_cap(q,vec3f(.207,.124,-.892),vec3f(.207,.124,.504),.023+.002*sin(T()*5.));
    h=U2(h,vec2f(blood,4.));
    return vec2f(.816*h.x,h.y);
}

fn collagen(p:vec3f)->vec2f {
    let t=tension();
    let y=p.y/(1.+.052*t);
    let wave=(.047-.038*t)*sin(13.*y+.3*sin(5.*p.z));
    let q=p.xz-vec2f(wave,.018*sin(9.*y));
    let row=clamp(round(q/.177),vec2f(-4.,-1.),vec2f(4.,1.));
    let uv=q-.177*row;
    let limit=.875+.063*cos(4.*row.x+row.y);
    let cord=max(length(uv)-.082,abs(y)-limit);
    let x=clamp(round((q.x-.0885)/.354),-2.,1.);
    let body=vec3f(q.x-.0885-.354*x,y-.393*cos(2.42*x+.31),q.y-.222);
    let cell=sd_ell(body,vec3f(.039,.342,.071));
    let nucleus=sd_ell(body-vec3f(0.,0.,.055),vec3f(.027,.129,.036));
    var h=U2(vec2f(cord,1.),vec2f(cell,2.));
    h=U2(h,vec2f(nucleus,3.));
    return vec2f(.607*h.x,h.y);
}

fn fibrils(p:vec3f)->vec2f {
    let t=tension();
    let q=vec3f(p.x-.024*(1.-t)*sin(p.y*6.),p.y/(1.+.017*t),p.z);
    let lane=clamp(round(q.x/.446),-1.,1.);
    let z=.129*cos(3.141593*lane);
    let local=vec3f(q.x-.446*lane,q.y,q.z-z);
    let r=length(local.xz);
    let phase=6.283185*(q.y/.316+.263*lane);
    let band=cos(phase);
    let tip=.657+.234*cos(lane*2.35);
    let radius=.201+.007*band+.003*cos(2.*phase);
    let fibril=max(r-radius,max(q.y-tip,-q.y-.891));
    let centre=lane==0.;
    let opening=select(-2.,min(local.z-.036,q.y-.19),centre);
    var h=vec2f(max(fibril,opening),select(1.,2.,band< -.178));
    // Exaggerated molecular rows show the longitudinal staggering.
    if(centre){
        let k=clamp(round(local.x/.047),-3.,3.);
        let top=.852+.071*sin(k*2.51);
        let strand=sd_cyl_y(vec3f(local.x-.047*k,q.y-.566,local.z-.06),.383,.018);
        let dy=q.y-.316*k;
        let seam=abs(dy-1.42*round(dy/1.42))-.023;
        h=U2(h,vec2f(max(max(strand,q.y-top),-seam),3.));
    }
    return vec2f(.84*h.x,h.y);
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    if(length(p)>1.42){return vec2f(length(p)-1.38,1.);}
    switch scene {
        case 0:{return junction(p);}
        case 1:{return fascicles(p);}
        case 2:{return collagen(p);}
        default:{return fibrils(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let fibre=vec3f(.902,.797,.578);
    let cool=vec3f(.463,.666,.688);
    let amber=vec3f(.964,.438,.116);
    let ruby=vec3f(.533,.052,.033);
    let grain=fbm(vec3f(p.x*52.,p.y*4.,p.z*48.));
    let face=abs(n.y);
    var c=fibre;
    if(scene==0){
        if(id==1){c=ruby*(.87+.134*cos(p.y*104.+6.*tension()));}
        if(id==3){c=amber;}
    }
    if(scene==1){
        if(id==2){c=cool;}
        if(id==3){c=vec3f(.627,.362,.226);}
        if(id==4){c=ruby;}
    }
    if(scene==2){
        if(id==2){c=vec3f(.103,.441,.419);}
        if(id==3){c=vec3f(.217,.081,.303);}
    }
    if(scene==3){
        if(id==2){c=vec3f(.519,.342,.197);}
        if(id==3){c=cool;}
    }
    let fibrillar=mix(.626+.75*grain,.814+.366*noise3(p*37.),face);
    return matb(c*fibrillar,select(.512,.324,face>.77),.397,.127,21.);
}
fn tint(scene:i32)->vec3f {return select(vec3f(.055,.019,.016),vec3f(.019,.034,.045),scene>0);}
