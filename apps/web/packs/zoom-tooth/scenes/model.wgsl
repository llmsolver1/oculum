// Section through a two-rooted mandibular molar. Positive z faces the observer.
fn molar(p:vec3f)->vec2f {
    let q=vec3f(abs(p.x),p.y,p.z);
    let crown=sd_box(p-vec3f(0.,.475,0.),vec3f(.528,.315,.436),.207);
    let cusp=sd_ell(vec3f(q.x-.259,p.y-.702,abs(p.z+.07)-.166),vec3f(.245,.216+.031*sign(p.x),.224));
    let cap=smin(crown,cusp,.064);
    let root=sd_cone_cap(q,vec3f(.192,.252,0.),vec3f(.389,-.936,-.055),.255,.067);
    let bulk=smin(cap,root,.149);
    let cavity=sd_box(p-vec3f(0.,.321,0.),vec3f(.264,.164,.19),.084);
    let horn=sd_cone_cap(q,vec3f(.163,.376,0.),vec3f(.244,.615,0.),.085,.024);
    let canal=sd_cone_cap(q,vec3f(.159,.212,0.),vec3f(.392,-.996,-.055),.088,.019);
    let pulp=smin(smin(cavity,horn,.052),canal,.127);
    let coating=.131*smoothstep(.206,.678,p.y);
    var id=select(2.,1.,bulk> -coating&&p.y>.206);
    if(p.y<=.206&&bulk> -.022){id=3.;}
    if(pulp<0.){id=4.;}
    var h=vec2f(max(bulk,p.z+.016),id);
    let beat=.004*pulse(0.)-.002;
    let vessel=sd_cone_cap(q,vec3f(.144,.28,-.015),vec3f(.389,-1.,-.033),.022+beat,.011);
    let branch=sd_cap(q,vec3f(.144,.28,-.015),vec3f(.213,.51,-.015),.013);
    h=U2(h,vec2f(smin(vessel,branch,.035),5.));
    let socket=sd_box(p+vec3f(0.,.52,.052),vec3f(.797,.624,.514),.14);
    let bone=max(max(socket,.05-bulk),p.z+.067);
    h=U2(h,vec2f(bone,6.));
    let gum=sd_box(p-vec3f(0.,.103,-.041),vec3f(.791,.137,.514),.122);
    return U2(h,vec2f(max(max(gum,-bulk),p.z+.042),7.));
}

fn tubules(p:vec3f)->vec2f {
    let q=p.xy+vec2f(.06*sin(3.*p.z),.082*cos(3.*p.z+.46*p.x));
    let cell=round(q/.32);
    let axis=q-cell*.32;
    let r=length(axis);
    let block=sd_box(p,vec3f(.859,.658,.678),.067);
    // Let the step follow the centre row so that the channels open
    // longitudinally as well as across the two transverse faces.
    let window=min(q.y,p.z+.25);
    let layer=max(block,window);
    let bore=.051+.01*sin(cell.y+cell.x)+.013*p.z;
    let d=max(layer,bore-r);
    let fibre=max(length(axis-vec2f(.008,0.))-.022,max(abs(p.z+.06)-.619,max(block,window-.025)));
    let h=U2(vec2f(d,select(1.,2.,r<bore+.028)),vec2f(fibre,3.));
    return vec2f(.79*h.x,h.y);
}

fn odontoblasts(p:vec3f)->vec2f {
    let index=clamp(round(p.x/.303),-2.,2.);
    let q=vec3f(p.x-.303*index,p.y,p.z);
    let w=.023*sin(p.y*6.+index);
    let column=sd_cone_cap(q,vec3f(0.,-.687,0.),vec3f(0.,.059,0.),.142,.108);
    let nucleus=sd_ell(q-vec3f(0.,-.586,0.),vec3f(.094,.16,.108));
    let neck=sd_cone_cap(vec3f(q.x-w,q.y,q.z),vec3f(0.,.025,0.),vec3f(0.,.89,0.),.063,.026);
    var h=vec2f(max(smin(column,neck,.063),p.z-.015),1.);
    h=U2(h,vec2f(nucleus,2.));
    let ledge=sd_box(p-vec3f(0.,.565,0.),vec3f(.826,.411,.321),.054);
    let channel=.071-length(vec2f(q.x-w,p.z));
    let dentin=max(max(ledge,channel),p.z);
    h=U2(h,vec2f(dentin,select(3.,4.,p.y>.355+.025*sin(23.*p.x))));
    let a=clamp(round((p.y+.285-.016*cos(36.*q.x))/.042),-2.,2.);
    let cisterna=sd_ell(vec3f(q.x,p.y+.285-.016*cos(36.*q.x)-a*.042,q.z-.018),vec3f(.086,.015,.029));
    return U2(h,vec2f(cisterna,5.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    switch scene {
        case 0: {return molar(p);}
        case 1: {return tubules(p);}
        default: {return odontoblasts(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let ivory=vec3f(.948,.873,.724);
    let ochre=vec3f(.837,.536,.233);
    let pulp=vec3f(.756,.146,.119);
    let cell=vec3f(.046,.415,.426);
    let grain=fbm(p*vec3f(28.,8.,19.));
    var c=ivory;
    if(scene==0){
        if(id==1){return matb(ivory*(.88+.23*grain),.83,.24,.062,19.);}
        if(id==2){c=ochre*(.955+.045*cos(127.*(p.y+.34*cos(5.*p.x))));}
        if(id==3){c=vec3f(.562,.348,.151);}
        if(id==4){c=pulp;}
        if(id==5){c=vec3f(.48,.014,.017);}
        if(id==6){c=ivory*(.48+.38*smoothstep(.32,.54,noise3(p*31.)));}
        if(id==7){c=vec3f(.77,.216,.175);}
    }
    if(scene==1){c=select(ochre,ivory,id==2);if(id==3){c=cell;}}
    if(scene==2){
        c=select(cell,vec3f(.24,.063,.323),id==2);
        if(id==3){c=ivory;}
        if(id==4){c=ochre;}
        if(id==5){c=vec3f(.954,.347,.094);}
    }
    return matb(c*(.76+.47*grain),.41,.4,.165,17.);
}
fn tint(scene:i32)->vec3f {return select(vec3f(.043,.024,.021),vec3f(.014,.032,.048),scene>0);}
