/* =====================================================================
   MÁY CHỤP CẮT LỚP QUANG HỌC - BẢN ĐƠN GIẢN NHẤT (Tổ 4, lớp 12A8)
   OpenSCAD: F5 để xem, View > Animate (FPS 10, Steps 100) để xem chạy.

   NGUYÊN LÝ (giữ nguyên): laser bắn song song trục Y -> xuyên qua phantom
   đặt trên bàn xoay -> bàn xoay gắn xe trượt chạy ngang trục X (tịnh tiến)
   -> tia ló rọi lên màn giấy -> WEBCAM chụp màn, đọc cường độ điểm sáng
   (vùng ROI) để tính p = -ln(I/I0). Sinogram p(theta, s) -> FBP bằng Python.

   VẬT LIỆU GIA CÔNG (không cần nhôm định hình, không cần đai):
     - Đế:        ván MDF/gỗ dán 400 x 300 x 10 mm
     - 2 khối đỡ: gỗ/MDF 15 x 100 x 40 mm, khoan 3 lỗ (2 thanh Ø8 + vít me)
     - Tấm xe:    MDF/acrylic 100 x 100 x 6 mm (cắt laser hoặc khoan tay)
     - 4 giá LM8UU: in 3D hoặc ghép gỗ 26 x 24 x 24 mm
     - Cột laser, tấm khe hẹp, màn giấy, đế webcam: ván gỗ/PVC cắt hình chữ nhật
     - Bàn xoay: gắn thẳng lên trục NEMA17 (truyền động trực tiếp, không đai)
   ===================================================================== */

part = "assembly";      // "assembly" | "carriage_plate" | "rail_block"
animate      = true;
s_manual     = 0;       // -50..50 mm khi animate=false
theta_manual = 0;       // độ
show_beam    = true;
$fn = 36;

// ----------------------------- THAM SỐ -------------------------------
fx = 400; fy = 300; bt = 10;          // đế
cx = fx/2; cy = fy/2;

rod_d = 8; rod_off = 35; rod_half = 120;
rod_z = bt + 24;
blk_t = 15; blk_in = 105; blk_h = 40; blk_w = 100;
stroke = 50;                          // hành trình ±50 mm = 100 vị trí x 1 mm

car_t = 6;
car_z = rod_z + 12;                   // mặt dưới tấm xe
P     = car_z + car_t;                // mặt trên tấm xe

plat_z = 44; plat_d = 70; plat_t = 4; // bàn xoay đặt trên trục động cơ
phan_d = 60; phan_h = 80;
beam_z = P + plat_z + plat_t + phan_h/2;

laser_y  = 40;                        // mặt trước cột laser
slit_y   = 90;                        // tấm khe hẹp
screen_y = 205;                       // màn giấy (sau tấm xe, y > cy+50)
cam_y    = 275;                       // mặt trước webcam

s     = animate ? stroke*sin($t*360) : s_manual;
theta = animate ? $t*360*4          : theta_manual;

module cylx(d,l){ rotate([0,90,0]) cylinder(d=d,h=l); }
module cyly(d,l){ rotate([-90,0,0]) cylinder(d=d,h=l); }

module nema17(h=40){
  color("dimgray") translate([-21,-21,0]) cube([42,42,h]);
  color("silver") cylinder(d=5,h=h+22);
}

// ------------------------- CHI TIẾT GIA CÔNG -------------------------
module rail_block(){                  // mặt trong tại x=0
  color("burlywood") difference(){
    translate([0,-blk_w/2,0]) cube([blk_t,blk_w,blk_h]);
    for(y=[-rod_off,rod_off]) translate([-1,y,rod_z-bt]) cylx(rod_d+0.2,blk_t+2);
    translate([-1,0,rod_z-bt]) cylx(9,blk_t+2);
  }
}

module carriage_plate(){              // tâm = tâm trục bàn xoay
  color("peru") difference(){
    translate([-50,-50,0]) cube([100,100,car_t]);
    translate([0,0,-1]) cylinder(d=24,h=car_t+2);
    for(ix=[-1,1],iy=[-1,1]) translate([ix*15.5,iy*15.5,-1]) cylinder(d=3.4,h=car_t+2);
  }
}

// ----------------------------- LẮP RÁP -------------------------------
module base(){ color("tan") cube([fx,fy,bt]); }

module linear_stage(){
  for(y=[-rod_off,rod_off]) color("lightgray")
    translate([cx-rod_half,cy+y,rod_z]) cylx(rod_d,2*rod_half);
  translate([cx+blk_in,cy,bt]) rail_block();
  translate([cx-blk_in,cy,bt]) mirror([1,0,0]) rail_block();
  color("gold") translate([cx-118,cy,rod_z]) cylx(8,250);           // vít me T8
  translate([cx+185,cy,rod_z]) rotate([0,-90,0]) nema17(40);         // NEMA17 #1
  color("slategray") translate([cx+120,cy,rod_z]) cylx(19,25);       // khớp nối
  color("burlywood") translate([cx+140,cy-25,bt]) {                  // giá động cơ
    cube([5,50,48]); translate([-30,0,0]) cube([35,50,4]);
  }
  color("red") translate([cx-blk_in-8,cy+30,bt+30]) cube([8,6,12]);  // công tắc gốc
}

module carriage(){
  translate([cx+s,cy,0]){
    for(ox=[-25,25],oy=[-rod_off,rod_off])
      color("burlywood") translate([ox-13,oy-12,rod_z-12]) cube([26,24,24]);
    color("goldenrod") translate([-7.5,0,rod_z]) cylx(22,15);        // đai ốc T8
    color("burlywood") translate([-10,-12,rod_z]) cube([20,24,12]);
    translate([0,0,car_z]) carriage_plate();
    translate([0,0,P]) nema17(40);                                    // NEMA17 #2 (bàn xoay)
    rotate(theta) {
      color("darkorange") translate([0,0,P+plat_z]) cylinder(d=plat_d,h=plat_t);
      translate([0,0,P+plat_z+plat_t]) phantom();
    }
  }
}

module phantom(){
  color([0.8,0.9,1,0.35]) cylinder(d=phan_d,h=phan_h);
  color([0.35,0.1,0.05]) {
    translate([10,6,2])   cylinder(d=14,h=phan_h-4);
    translate([-12,-8,2]) cylinder(d=9, h=phan_h-4);
    translate([-4,16,2])  cylinder(d=6, h=phan_h-4);
  }
}

module optics(){
  // cột + module laser
  color("burlywood") translate([cx-25,laser_y-20,bt]) cube([50,20,beam_z-bt+15]);
  color("red") translate([cx,laser_y,beam_z]) cyly(10,30);
  // tấm khe hẹp (lỗ Ø1 mm)
  color("black") translate([cx-15,slit_y,bt]) difference(){
    cube([30,2,beam_z-bt+15]);
    translate([15,-1,beam_z-bt]) cyly(1.2,4);
  }
  // màn giấy (giấy can / giấy nến dán lên ván)
  color([1,1,0.9,0.8]) translate([cx-25,screen_y,bt]) cube([50,2,beam_z-bt+25]);
  // webcam + đế (ống kính hướng về màn)
  color("burlywood") translate([cx-20,cam_y+3,bt]) cube([40,20,beam_z-15-bt]);
  color("dimgray")   translate([cx-30,cam_y,beam_z-15]) cube([60,25,30]);
  color("black")     translate([cx,cam_y-3,beam_z]) cyly(22,3);
  // tia laser
  if(show_beam) color([1,0,0,0.7]) translate([cx,laser_y+30,beam_z]) cyly(1.5,screen_y-laser_y-30);
}

module electronics(){                 // 1 hộp: ESP32 + 2 driver + nguồn 12V
  color([0.3,0.3,0.35,0.5]) translate([30,20,bt]) cube([100,70,30]);
}

module assembly(){ base(); linear_stage(); carriage(); optics(); electronics(); }

if(part=="assembly") assembly();
else if(part=="carriage_plate") carriage_plate();
else if(part=="rail_block") rail_block();