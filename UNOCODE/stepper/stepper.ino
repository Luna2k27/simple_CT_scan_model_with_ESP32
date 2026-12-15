#include <Arduino.h>
#include <stdlib.h>
#include <string.h>

// ============================================================================
// Điều khiển Motor quay DC của YOLO UNO KIT cắm vào cổng Grove A3-A2
// Bo mạch: ESP32-S3 / OhStem YOLO UNO
// Giao tiếp USB Serial (115200 baud) với 3D Scanner Studio
//
// Lệnh Serial (kết thúc bằng '\n'):
//   SPEED <0..100>   -> Đặt tốc độ quay theo % PWM (0 = dừng, 100 = tối đa).
//   PWM <0..255>     -> Đặt trực tiếp giá trị PWM (0..255).
//   RPM <0..12>      -> Tương thích ngược (quy đổi tuyến tính sang 0..100%).
//   DIR <1|-1>       -> Chiều quay: +1 kích chân A3 (thuận), -1 kích chân A2 (ngược).
//   START            -> Chạy motor ở tốc độ hiện tại.
//   STOP             -> Dừng motor (PWM = 0 trên cả A3 và A2).
//   STATUS           -> Trả về trạng thái hiện tại.
// ============================================================================

// Tự động chọn đúng cổng USB-C (COM7) trên ESP32-S3 ngay cả khi trong Arduino IDE
// đang để "USB CDC On Boot: Disabled" (khởi tạo trực tiếp HWCDC cho arduino-esp32 v3.x).
#if defined(CONFIG_IDF_TARGET_ESP32S3) && defined(ARDUINO_USB_MODE) && (ARDUINO_USB_MODE == 1) && (!defined(ARDUINO_USB_CDC_ON_BOOT) || ARDUINO_USB_CDC_ON_BOOT == 0)
#include <HWCDC.h>
HWCDC CmdUsbSerial;
#define CMD_SERIAL CmdUsbSerial
#else
#define CMD_SERIAL Serial
#endif

// Cổng Grove A3-A2 trên YOLO UNO:
// - Module quạt/motor 1 dây PWM: dây Vàng (A3) hoặc Trắng (A2).
// - Module motor cầu H 2 dây (L9110): A3 = INA, A2 = INB (đảo chiều được).
const uint8_t PIN_MOTOR_A = A3;
const uint8_t PIN_MOTOR_B = A2;

float speedPercent = 50.0f;  // Mặc định 50% khi cấp nguồn để kiểm tra motor quay ngay
int8_t direction = 1;        // +1: xuất PWM trên A3 (A2=0); -1: xuất PWM trên A2 (A3=0)
bool motorRunning = true;

char cmdBuf[64];
uint8_t cmdLen = 0;

uint8_t currentPwmDuty() {
  if (!motorRunning || speedPercent <= 0.5f) {
    return 0;
  }
  float clamped = speedPercent;
  if (clamped > 100.0f) clamped = 100.0f;
  return static_cast<uint8_t>((clamped * 255.0f) / 100.0f + 0.5f);
}

void applyMotorOutput() {
  const uint8_t duty = currentPwmDuty();
  if (duty == 0) {
    analogWrite(PIN_MOTOR_A, 0);
    analogWrite(PIN_MOTOR_B, 0);
  } else if (direction >= 0) {
    analogWrite(PIN_MOTOR_B, 0);
    analogWrite(PIN_MOTOR_A, duty);
  } else {
    analogWrite(PIN_MOTOR_A, 0);
    analogWrite(PIN_MOTOR_B, duty);
  }
}

void sendStatus() {
  CMD_SERIAL.print("OK RUN=");
  CMD_SERIAL.print(motorRunning && speedPercent > 0.5f ? 1 : 0);
  CMD_SERIAL.print(" SPEED=");
  CMD_SERIAL.print(speedPercent, 0);
  CMD_SERIAL.print("% PWM=");
  CMD_SERIAL.print(currentPwmDuty());
  CMD_SERIAL.print(" DIR=");
  CMD_SERIAL.print(direction >= 0 ? 1 : -1);
  CMD_SERIAL.print(" PINS=A3(GPIO");
  CMD_SERIAL.print(PIN_MOTOR_A);
  CMD_SERIAL.print("),A2(GPIO");
  CMD_SERIAL.print(PIN_MOTOR_B);
  CMD_SERIAL.println(")");
}

void handleCommand(const char* line) {
  while (*line == ' ' || *line == '\t') {
    line++;
  }
  if (*line == '\0') {
    return;
  }

  if (strncmp(line, "SPEED", 5) == 0 && (line[5] == ' ' || line[5] == ':' || line[5] == '=')) {
    float val = static_cast<float>(atof(line + 6));
    if (val < 0.0f) val = 0.0f;
    if (val > 100.0f) val = 100.0f;
    speedPercent = val;
    motorRunning = (speedPercent > 0.5f);
    applyMotorOutput();
    sendStatus();
  } else if (strncmp(line, "PWM", 3) == 0 && (line[3] == ' ' || line[3] == ':' || line[3] == '=')) {
    int duty = atoi(line + 4);
    if (duty < 0) duty = 0;
    if (duty > 255) duty = 255;
    speedPercent = (static_cast<float>(duty) * 100.0f) / 255.0f;
    motorRunning = (duty > 0);
    applyMotorOutput();
    sendStatus();
  } else if (strncmp(line, "RPM", 3) == 0 && (line[3] == ' ' || line[3] == ':' || line[3] == '=')) {
    float rpm = static_cast<float>(atof(line + 4));
    if (rpm < 0.0f) rpm = 0.0f;
    if (rpm > 12.0f) rpm = 12.0f;
    speedPercent = (rpm / 12.0f) * 100.0f;
    motorRunning = (speedPercent > 0.5f);
    applyMotorOutput();
    sendStatus();
  } else if (strncmp(line, "DIR", 3) == 0 && (line[3] == ' ' || line[3] == ':' || line[3] == '=')) {
    const int d = atoi(line + 4);
    direction = (d < 0) ? -1 : 1;
    applyMotorOutput();
    sendStatus();
  } else if (strcmp(line, "STOP") == 0) {
    motorRunning = false;
    applyMotorOutput();
    sendStatus();
  } else if (strcmp(line, "START") == 0 || strcmp(line, "RUN") == 0) {
    if (speedPercent <= 0.5f) {
      speedPercent = 50.0f;
    }
    motorRunning = true;
    applyMotorOutput();
    sendStatus();
  } else if (strcmp(line, "STATUS") == 0 || strcmp(line, "PING") == 0) {
    sendStatus();
  } else {
    CMD_SERIAL.print("ERR UNKNOWN_CMD=");
    CMD_SERIAL.println(line);
  }
}

void pollSerialCommands() {
  while (CMD_SERIAL.available() > 0) {
    const char c = static_cast<char>(CMD_SERIAL.read());
    if (c == '\r') {
      continue;
    }
    if (c == '\n') {
      cmdBuf[cmdLen] = '\0';
      handleCommand(cmdBuf);
      cmdLen = 0;
    } else if (cmdLen < sizeof(cmdBuf) - 1) {
      cmdBuf[cmdLen++] = c;
    } else {
      cmdLen = 0;
    }
  }
}

void setup() {
  pinMode(PIN_MOTOR_A, OUTPUT);
  pinMode(PIN_MOTOR_B, OUTPUT);
  analogWrite(PIN_MOTOR_A, 0);
  analogWrite(PIN_MOTOR_B, 0);

  CMD_SERIAL.begin(115200);
  applyMotorOutput();
}

void loop() {
  pollSerialCommands();
  yield();
}
