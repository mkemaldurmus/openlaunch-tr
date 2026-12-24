//! Diagnostic Trouble Code (DTC) encoding, decoding and an offline description
//! lookup for common SAE J2012 / ISO 14229 codes.
//!
//! SAE J2012 / OBD-II uses 2 bytes per code (`U0158` -> `C1 58`), while UDS
//! (ISO 14229-1) uses 3 bytes: the same 2 bytes plus a Failure Type Byte (FTB)
//! such as `2F` for "signal invalid" / general failure.

use crate::transport::{Error, Result};

const DTC_DESCRIPTIONS: &[(&str, &str)] = &[
    ("B1000", "Electronic control unit malfunction"),
    ("C0035", "Left front wheel speed sensor circuit malfunction"),
    ("C0040", "Right front wheel speed sensor circuit malfunction"),
    ("C0110", "Pump motor circuit malfunction"),
    ("C1200", "Left front wheel speed sensor malfunction"),
    ("C1234", "Wheel speed sensor input signal missing"),
    ("P0001", "Fuel Volume Regulator A Control Circuit/Open"),
    ("P0002", "Fuel Volume Regulator A Control Circuit Range/Performance"),
    ("P0003", "Fuel Volume Regulator A Control Circuit Low"),
    ("P0004", "Fuel Volume Regulator A Control Circuit High"),
    ("P0005", "Fuel Shutoff Valve A Control Circuit/Open"),
    ("P0006", "Fuel Shutoff Valve A Control Circuit Low"),
    ("P0007", "Fuel Shutoff Valve A Control Circuit High"),
    ("P0008", "Engine Position System Performance Bank 1"),
    ("P0009", "Engine Position System Performance Bank 2"),
    ("P000A", "A Camshaft Position Slow Response Bank 1"),
    ("P000B", "B Camshaft Position Slow Response Bank 1"),
    ("P000E", "Fuel Volume Regulator Control Exceeded Learning Limit"),
    ("P000F", "Fuel System Over Pressure Relief Valve Activated"),
    ("P0010", "\"A\" Camshaft Position Actuator Circuit (Bank 1)"),
    ("P0011", "Intake camshaft position timing over-advanced or system performance (bank 1)"),
    ("P0012", "\"A\" Camshaft Position - Timing Over-Retarded (Bank 1)"),
    ("P0013", "\"B\" Camshaft Position Actuator Circuit (Bank 1)"),
    ("P0014", "\"B\" Camshaft Position - Timing Over-Advanced or System Performance (Bank 1)"),
    ("P0015", "\"B\" Camshaft Position - Timing Over-Retarded (Bank 1)"),
    ("P0016", "Crankshaft/camshaft position correlation (bank 1 sensor A)"),
    ("P0017", "Crankshaft Position - Camshaft Position Correlation (Bank 1 Sensor B)"),
    ("P0018", "Crankshaft Position - Camshaft Position Correlation (Bank 2 Sensor A)"),
    ("P0019", "Crankshaft Position - Camshaft Position Correlation (Bank 2 Sensor B)"),
    ("P0020", "\"A\" Camshaft Position Actuator Circuit (Bank 2)"),
    ("P0021", "\"A\" Camshaft Position - Timing Over-Advanced or System Performance (Bank 2)"),
    ("P0022", "\"A\" Camshaft Position - Timing Over-Retarded (Bank 2)"),
    ("P0024", "\"B\" Camshaft Position - Timing Over-Advanced or System Performance (Bank 2)"),
    ("P0026", "Intake Valve Control Solenoid Circuit Range/Performance (Bank 1)"),
    ("P0027", "Exhaust Valve Control Solenoid Circuit Range/Performance (Bank 1)"),
    ("P0028", "Intake Valve Control Solenoid Circuit Range/Performance (Bank 2)"),
    ("P0029", "Exhaust Valve Control Solenoid Circuit Range/Performance (Bank 2)"),
    ("P0030", "Heated oxygen sensor heater control circuit (bank 1 sensor 1)"),
    ("P0031", "HO2S Heater Control Circuit Low (Bank 1 Sensor 1)"),
    ("P0032", "HO2S Heater Control Circuit High (Bank 1 Sensor 1)"),
    ("P0033", "Turbocharger/Supercharger Bypass Valve A Control Circuit"),
    ("P0034", "Turbocharger/Supercharger Bypass Valve A Control Circuit Low"),
    ("P0035", "Turbocharger/Supercharger Bypass Valve A Control Circuit High"),
    ("P0036", "HO2S Heater Control Circuit (Bank 1 Sensor 2)"),
    ("P0037", "HO2S Heater Control Circuit Low (Bank 1 Sensor 2)"),
    ("P0038", "HO2S Heater Control Circuit High (Bank 1 Sensor 2)"),
    ("P0039", "Turbocharger/Supercharger Bypass Valve A Control Circuit Range/Performance"),
    ("P003A", "Turbocharger/Supercharger Boost Control A Position Exceeded Learning Limit"),
    ("P003B", "Turbocharger/Supercharger Boost Control B Position Exceeded Learning Limit"),
    ("P0040", "O2 Sensor Signals Swapped Bank 1 Sensor 1/Bank 2 Sensor 1"),
    ("P0041", "O2 Sensor Signals Swapped Bank 1 Sensor 2/Bank 2 Sensor 2"),
    ("P0042", "HO2S Heater Control Circuit (Bank 1 Sensor 3)"),
    ("P0043", "HO2S Heater Control Circuit Low (Bank 1 Sensor 3)"),
    ("P0044", "HO2S Heater Control Circuit High (Bank 1 Sensor 3)"),
    ("P0045", "Turbocharger/Supercharger Boost Control A Circuit/Open"),
    ("P0046", "Turbocharger/Supercharger Boost Control A Circuit Range/Performance"),
    ("P0047", "Turbocharger/Supercharger Boost Control A Circuit Low"),
    ("P0048", "Turbocharger/Supercharger Boost Control A Circuit High"),
    ("P0049", "Turbocharger/Supercharger A Turbine Overspeed"),
    ("P0050", "HO2S Heater Control Circuit (Bank 2 Sensor 1)"),
    ("P0051", "HO2S Heater Control Circuit Low (Bank 2 Sensor 1)"),
    ("P0052", "HO2S Heater Control Circuit High (Bank 2 Sensor 1)"),
    ("P0053", "HO2S Heater Resistance Bank 1 Sensor 1"),
    ("P0065", "Air Assisted Injector Control Range/Performance"),
    ("P0066", "Air Assisted Injector Control Circuit Low"),
    ("P0067", "Air Assisted Injector Control Circuit High"),
    ("P0068", "MAP/MAF - Throttle Position Correlation"),
    ("P0069", "Manifold Absolute Pressure - Barometric Pressure Correlation"),
    ("P006A", "MAP - Mass or Volume Air Flow Correlation Bank 1"),
    ("P006B", "MAP - Exhaust Pressure Correlation"),
    ("P006C", "MAP - Turbocharger/Supercharger Inlet Pressure Correlation"),
    ("P0070", "Ambient Air Temperature Sensor Circuit A"),
    ("P0071", "Ambient Air Temperature Sensor Circuit A Range/Performance"),
    ("P0072", "Ambient Air Temperature Sensor Circuit A Low"),
    ("P0073", "Ambient Air Temperature Sensor Circuit A High"),
    ("P0074", "Ambient Air Temperature Sensor Circuit A Intermittent/Erratic"),
    ("P0075", "Intake Valve Control Solenoid Circuit Bank 1"),
    ("P0076", "Intake Valve Control Solenoid Circuit Low Bank 1"),
    ("P0077", "Intake Valve Control Solenoid Circuit High Bank 1"),
    ("P007B", "Charge Air Cooler Temperature Sensor Circuit Range/Performance Bank 1"),
    ("P007C", "Charge Air Cooler Temperature Sensor Circuit Low Bank 1"),
    ("P007D", "Charge Air Cooler Temperature Sensor Circuit High Bank 1"),
    ("P0087", "Fuel Rail/System Pressure - Too Low"),
    ("P0088", "Fuel Rail/System Pressure - Too High"),
    ("P0089", "Fuel Pressure Regulator A Performance"),
    ("P008A", "Low Pressure Fuel System Pressure - Too Low"),
    ("P008B", "Low Pressure Fuel System Pressure - Too High"),
    ("P0090", "Fuel Pressure Regulator A Control Circuit/Open"),
    ("P0091", "Fuel Pressure Regulator A Control Circuit Low"),
    ("P0092", "Fuel Pressure Regulator A Control Circuit High"),
    ("P0093", "Fuel System Leak Detected - Large Leak"),
    ("P0094", "Fuel System Leak Detected - Small Leak"),
    ("P0100", "Mass or volume air flow circuit malfunction"),
    ("P0101", "Mass or volume air flow circuit range/performance"),
    ("P0102", "Mass or volume air flow circuit low input"),
    ("P0103", "Mass or volume air flow circuit high input"),
    ("P0104", "Mass or Volume Air Flow Sensor A Circuit Intermittent"),
    ("P0105", "Manifold Absolute Pressure/Barometric Pressure Sensor Circuit"),
    ("P0106", "Manifold absolute pressure/barometric pressure circuit range/performance"),
    ("P0107", "Manifold absolute pressure/barometric pressure circuit low input"),
    ("P0108", "Manifold absolute pressure/barometric pressure circuit high input"),
    ("P0109", "Manifold Absolute Pressure/Barometric Pressure Sensor Circuit Intermittent"),
    ("P0110", "Intake air temperature circuit malfunction"),
    ("P0111", "Intake Air Temperature Sensor 1 Circuit Range/Performance Bank 1"),
    ("P0112", "Intake air temperature circuit low input"),
    ("P0113", "Intake air temperature circuit high input"),
    ("P0115", "Engine coolant temperature circuit malfunction"),
    ("P0116", "Engine coolant temperature circuit range/performance"),
    ("P0117", "Engine coolant temperature circuit low input"),
    ("P0118", "Engine coolant temperature circuit high input"),
    ("P0120", "Throttle/pedal position sensor/switch A circuit malfunction"),
    ("P0121", "Throttle/pedal position sensor/switch A circuit range/performance"),
    ("P0122", "Throttle/pedal position sensor/switch A circuit low input"),
    ("P0123", "Throttle/pedal position sensor/switch A circuit high input"),
    ("P0125", "Insufficient coolant temperature for closed loop fuel control"),
    ("P0128", "Coolant thermostat (coolant temperature below regulating temperature)"),
    ("P0130", "Oxygen sensor circuit malfunction (bank 1 sensor 1)"),
    ("P0131", "Oxygen sensor circuit low voltage (bank 1 sensor 1)"),
    ("P0132", "Oxygen sensor circuit high voltage (bank 1 sensor 1)"),
    ("P0133", "Oxygen sensor circuit slow response (bank 1 sensor 1)"),
    ("P0134", "Oxygen sensor circuit no activity detected (bank 1 sensor 1)"),
    ("P0135", "Oxygen sensor heater circuit malfunction (bank 1 sensor 1)"),
    ("P0136", "Oxygen sensor circuit malfunction (bank 1 sensor 2)"),
    ("P0140", "O2 Sensor Circuit No Activity Detected Bank 1 Sensor 2"),
    ("P0141", "Oxygen sensor heater circuit malfunction (bank 1 sensor 2)"),
    ("P0142", "O2 Sensor Circuit Bank 1 Sensor 3"),
    ("P0143", "O2 Sensor Circuit Low Voltage Bank 1 Sensor 3"),
    ("P0144", "O2 Sensor Circuit High Voltage Bank 1 Sensor 3"),
    ("P0147", "O2 Sensor Heater Circuit Bank 1 Sensor 3"),
    ("P0148", "Fuel Delivery Error"),
    ("P0149", "Fuel Timing Error"),
    ("P0150", "O2 Sensor Circuit Bank 2 Sensor 1"),
    ("P0151", "O2 Sensor Circuit Low Voltage Bank 2 Sensor 1"),
    ("P0152", "O2 Sensor Circuit High Voltage Bank 2 Sensor 1"),
    ("P0154", "O2 Sensor Circuit No Activity Detected Bank 2 Sensor 1"),
    ("P0155", "O2 Sensor Heater Circuit Bank 2 Sensor 1"),
    ("P0156", "O2 Sensor Circuit Bank 2 Sensor 2"),
    ("P0157", "O2 Sensor Circuit Low Voltage Bank 2 Sensor 2"),
    ("P0158", "O2 Sensor Circuit High Voltage Bank 2 Sensor 2"),
    ("P0160", "O2 Sensor Circuit No Activity Detected Bank 2 Sensor 2"),
    ("P0161", "O2 Sensor Heater Circuit Bank 2 Sensor 2"),
    ("P0162", "O2 Sensor Circuit Bank 2 Sensor 3"),
    ("P0163", "O2 Sensor Circuit Low Voltage Bank 2 Sensor 3"),
    ("P0164", "O2 Sensor Circuit High Voltage Bank 2 Sensor 3"),
    ("P0168", "Fuel Temperature Too High"),
    ("P0169", "Incorrect Fuel Composition"),
    ("P0170", "Fuel Trim Bank 1"),
    ("P0171", "System too lean (bank 1)"),
    ("P0172", "System too rich (bank 1)"),
    ("P0173", "Fuel Trim Bank 2"),
    ("P0174", "System too lean (bank 2)"),
    ("P0175", "System too rich (bank 2)"),
    ("P0176", "Fuel Composition Sensor Circuit"),
    ("P0177", "Fuel Composition Sensor Circuit Range/Performance"),
    ("P0178", "Fuel Composition Sensor Circuit Low"),
    ("P0179", "Fuel Composition Sensor Circuit High"),
    ("P017A", "Cylinder Head Temperature Sensor A Circuit"),
    ("P017B", "Cylinder Head Temperature Sensor A Range/Performance"),
    ("P017C", "Cylinder Head Temperature Sensor A Circuit Low"),
    ("P017D", "Cylinder Head Temperature Sensor A Circuit High"),
    ("P0180", "Fuel Temperature Sensor A Circuit"),
    ("P0181", "Fuel Temperature Sensor A Circuit Range/Performance"),
    ("P0182", "Fuel Temperature Sensor A Circuit Low"),
    ("P0183", "Fuel Temperature Sensor A Circuit High"),
    ("P0185", "Fuel Temperature Sensor B Circuit"),
    ("P0186", "Fuel Temperature Sensor B Circuit Range/Performance"),
    ("P0187", "Fuel Temperature Sensor B Circuit Low"),
    ("P0188", "Fuel Temperature Sensor B Circuit High"),
    ("P0190", "Fuel Rail Pressure Sensor A Circuit"),
    ("P0191", "Fuel Rail Pressure Sensor A Circuit Range/Performance"),
    ("P0192", "Fuel Rail Pressure Sensor A Circuit Low"),
    ("P0193", "Fuel Rail Pressure Sensor A Circuit High"),
    ("P0195", "Engine Oil Temperature Sensor A Circuit"),
    ("P0196", "Engine Oil Temperature Sensor A Range/Performance"),
    ("P0197", "Engine Oil Temperature Sensor A Circuit Low"),
    ("P0198", "Engine Oil Temperature Sensor A Circuit High"),
    ("P0200", "Injector circuit malfunction"),
    ("P0201", "Injector circuit/open - cylinder 1"),
    ("P0202", "Injector circuit/open - cylinder 2"),
    ("P0203", "Injector circuit/open - cylinder 3"),
    ("P0204", "Injector circuit/open - cylinder 4"),
    ("P0205", "Cylinder 5 Injector A Circuit/Open"),
    ("P0206", "Cylinder 6 Injector A Circuit/Open"),
    ("P0207", "Cylinder 7 Injector A Circuit/Open"),
    ("P0208", "Cylinder 8 Injector A Circuit/Open"),
    ("P0209", "Cylinder 9 Injector A Circuit/Open"),
    ("P020A", "Cylinder 1 Injection Timing"),
    ("P020B", "Cylinder 2 Injection Timing"),
    ("P020C", "Cylinder 3 Injection Timing"),
    ("P020D", "Cylinder 4 Injection Timing"),
    ("P020E", "Cylinder 5 Injection Timing"),
    ("P020F", "Cylinder 6 Injection Timing"),
    ("P0210", "Cylinder 10 Injector A Circuit/Open"),
    ("P0211", "Cylinder 11 Injector A Circuit/Open"),
    ("P0212", "Cylinder 12 Injector A Circuit/Open"),
    ("P0213", "Cold Start Injector 1"),
    ("P0214", "Cold Start Injector 2"),
    ("P0215", "Engine Shutoff Solenoid"),
    ("P0216", "Injector/Injection Timing Control Circuit"),
    ("P0217", "Engine Coolant Over Temperature Condition"),
    ("P0218", "Transmission Fluid Temperature Sensor A Over Temperature Condition"),
    ("P0219", "Engine Overspeed Condition"),
    ("P0220", "Throttle/Pedal Position Sensor/Switch B Circuit"),
    ("P0221", "Throttle/Pedal Position Sensor/Switch B Circuit Range/Performance"),
    ("P0222", "Throttle/Pedal Position Sensor/Switch B Circuit Low"),
    ("P0223", "Throttle/Pedal Position Sensor/Switch B Circuit High"),
    ("P0224", "Throttle/Pedal Position Sensor/Switch B Circuit Intermittent"),
    ("P0225", "Throttle/Pedal Position Sensor/Switch C Circuit"),
    ("P0226", "Throttle/Pedal Position Sensor/Switch C Circuit Range/Performance"),
    ("P0227", "Throttle/Pedal Position Sensor/Switch C Circuit Low"),
    ("P0228", "Throttle/Pedal Position Sensor/Switch C Circuit High"),
    ("P0229", "Throttle/Pedal Position Sensor/Switch C Circuit Intermittent"),
    ("P0230", "Fuel pump primary circuit malfunction"),
    ("P0231", "Fuel Pump Secondary Circuit Low"),
    ("P0232", "Fuel Pump Secondary Circuit High"),
    ("P0233", "Fuel Pump Secondary Circuit Intermittent"),
    ("P0234", "Turbocharger/supercharger overboost condition"),
    ("P0235", "Turbocharger/Supercharger Boost Sensor A Circuit"),
    ("P0236", "Turbocharger/Supercharger Boost Sensor A Circuit Range/Performance"),
    ("P0237", "Turbocharger/Supercharger Boost Sensor A Circuit Low"),
    ("P0238", "Turbocharger/Supercharger Boost Sensor A Circuit High"),
    ("P023F", "Fuel Pump Secondary Circuit/Open"),
    ("P0240", "Turbocharger/Supercharger Boost Sensor B Circuit Range/Performance"),
    ("P0241", "Turbocharger/Supercharger Boost Sensor B Circuit Low"),
    ("P0242", "Turbocharger/Supercharger Boost Sensor B Circuit High"),
    ("P0243", "Turbocharger/supercharger wastegate solenoid A"),
    ("P0244", "Turbocharger/Supercharger Wastegate Actuator A Range/Performance"),
    ("P0245", "Turbocharger/Supercharger Wastegate Actuator A Low"),
    ("P0246", "Turbocharger/Supercharger Wastegate Actuator A High"),
    ("P0247", "Turbocharger/Supercharger Wastegate Actuator B"),
    ("P0248", "Turbocharger/Supercharger Wastegate Actuator B Range/Performance"),
    ("P0249", "Turbocharger/Supercharger Wastegate Actuator B Low"),
    ("P024A", "Charge Air Cooler Bypass Control A Range/Performance"),
    ("P024B", "Charge Air Cooler Bypass Control A Stuck"),
    ("P024C", "Charge Air Cooler Bypass Position Sensor A Circuit"),
    ("P024D", "Charge Air Cooler Bypass Position Sensor A Circuit Range/Performance"),
    ("P024E", "Charge Air Cooler Bypass Position Sensor A Circuit Low"),
    ("P024F", "Charge Air Cooler Bypass Position Sensor A Circuit High"),
    ("P0250", "Turbocharger/Supercharger Wastegate Actuator B High"),
    ("P0251", "Injection Pump Fuel Metering Control A (Cam/Rotor/Injector)"),
    ("P0252", "Injection Pump Fuel Metering Control A Range/Performance (Cam/Rotor/Injector)"),
    ("P0253", "Injection Pump Fuel Metering Control A Low (Cam/Rotor/Injector)"),
    ("P0254", "Injection Pump Fuel Metering Control A High (Cam/Rotor/Injector)"),
    ("P0255", "Injection Pump Fuel Metering Control A Intermittent (Cam/Rotor/Injector)"),
    ("P0256", "Injection Pump Fuel Metering Control B (Cam/Rotor/Injector)"),
    ("P0257", "Injection Pump Fuel Metering Control B Range/Performance (Cam/Rotor/Injector)"),
    ("P0258", "Injection Pump Fuel Metering Control B Low (Cam/Rotor/Injector)"),
    ("P0259", "Injection Pump Fuel Metering Control B High (Cam/Rotor/Injector)"),
    ("P025A", "Fuel Pump Module A Control Circuit/Open"),
    ("P025B", "Fuel Pump Module A Control Circuit Range/Performance"),
    ("P025C", "Fuel Pump Module A Control Circuit Low"),
    ("P025D", "Fuel Pump Module A Control Circuit High"),
    ("P025E", "Turbocharger/Supercharger Boost Sensor A Intermittent/Erratic"),
    ("P025F", "Turbocharger/Supercharger Boost Sensor B Intermittent/Erratic"),
    ("P0260", "Injection Pump Fuel Metering Control B Intermittent (Cam/Rotor/Injector)"),
    ("P0261", "Cylinder 1 Injector A Circuit Low"),
    ("P0262", "Cylinder 1 Injector A Circuit High"),
    ("P0263", "Cylinder 1 Contribution/Balance"),
    ("P0264", "Cylinder 2 Injector A Circuit Low"),
    ("P0265", "Cylinder 2 Injector A Circuit High"),
    ("P0266", "Cylinder 2 Contribution/Balance"),
    ("P0267", "Cylinder 3 Injector A Circuit Low"),
    ("P0268", "Cylinder 3 Injector A Circuit High"),
    ("P0269", "Cylinder 3 Contribution/Balance"),
    ("P026A", "Charge Air Cooler Efficiency Below Threshold"),
    ("P026B", "Injection Timing Performance"),
    ("P026C", "Fuel Injection Quantity A Lower Than Expected"),
    ("P026D", "Fuel Injection Quantity A Higher Than Expected"),
    ("P026E", "Charge Air Cooler Coolant Pump A Performance"),
    ("P026F", "Coolant Thermostat Performance"),
    ("P0270", "Cylinder 4 Injector A Circuit Low"),
    ("P0271", "Cylinder 4 Injector A Circuit High"),
    ("P0272", "Cylinder 4 Contribution/Balance"),
    ("P0273", "Cylinder 5 Injector A Circuit Low"),
    ("P0274", "Cylinder 5 Injector A Circuit High"),
    ("P0275", "Cylinder 5 Contribution/Balance"),
    ("P0276", "Cylinder 6 Injector A Circuit Low"),
    ("P0277", "Cylinder 6 Injector A Circuit High"),
    ("P0278", "Cylinder 6 Contribution/Balance"),
    ("P0279", "Cylinder 7 Injector A Circuit Low"),
    ("P027A", "Fuel Pump Module B Control Circuit/Open"),
    ("P027B", "Fuel Pump Module B Control Circuit Range/Performance"),
    ("P027C", "Fuel Pump Module B Control Circuit Low"),
    ("P027D", "Fuel Pump Module B Control Circuit High"),
    ("P027E", "Cold Start Fuel Injection Quantity A Lower Than Expected"),
    ("P027F", "Cold Start Fuel Injection Quantity A Higher Than Expected"),
    ("P0280", "Cylinder 7 Injector A Circuit High"),
    ("P0281", "Cylinder 7 Contribution/Balance"),
    ("P0282", "Cylinder 8 Injector A Circuit Low"),
    ("P0283", "Cylinder 8 Injector A Circuit High"),
    ("P0284", "Cylinder 8 Contribution/Balance"),
    ("P0285", "Cylinder 9 Injector A Circuit Low"),
    ("P0286", "Cylinder 9 Injector A Circuit High"),
    ("P0287", "Cylinder 9 Contribution/Balance"),
    ("P0288", "Cylinder 10 Injector A Circuit Low"),
    ("P0289", "Cylinder 10 Injector A Circuit High"),
    ("P028A", "Charge Air Cooler Cooling Fan Control Circuit/Open"),
    ("P028B", "Charge Air Cooler Cooling Fan Performance/Stuck Off"),
    ("P028C", "Charge Air Cooler Cooling Fan Stuck On"),
    ("P028D", "Charge Air Cooler Cooling Fan Control Circuit Low"),
    ("P028E", "Charge Air Cooler Cooling Fan Control Circuit High"),
    ("P028F", "Charge Air Cooler Cooling Fan Control Circuit Driver Performance"),
    ("P0290", "Cylinder 10 Contribution/Balance"),
    ("P0291", "Cylinder 11 Injector A Circuit Low"),
    ("P0292", "Cylinder 11 Injector A Circuit High"),
    ("P0293", "Cylinder 11 Contribution/Balance"),
    ("P0294", "Cylinder 12 Injector A Circuit Low"),
    ("P0295", "Cylinder 12 Injector A Circuit High"),
    ("P0296", "Cylinder 12 Contribution/Balance"),
    ("P0297", "Vehicle Overspeed Condition"),
    ("P0298", "Engine Oil Over Temperature"),
    ("P0299", "Turbocharger/supercharger underboost condition"),
    ("P029A", "Cylinder 1 - Fuel Trim at Max Limit"),
    ("P029B", "Cylinder 1 - Fuel Trim at Min Limit"),
    ("P029C", "Cylinder 1 - Injector Restricted"),
    ("P029D", "Cylinder 1 - Injector Leaking"),
    ("P029E", "Cylinder 2 - Fuel Trim at Max Limit"),
    ("P029F", "Cylinder 2 - Fuel Trim at Min Limit"),
    ("P0300", "Random or multiple cylinder misfire detected"),
    ("P0301", "Cylinder 1 misfire detected"),
    ("P0302", "Cylinder 2 misfire detected"),
    ("P0303", "Cylinder 3 misfire detected"),
    ("P0304", "Cylinder 4 misfire detected"),
    ("P0305", "Cylinder 5 misfire detected"),
    ("P0306", "Cylinder 6 misfire detected"),
    ("P0307", "Cylinder 7 misfire detected"),
    ("P0308", "Cylinder 8 misfire detected"),
    ("P0309", "Cylinder 9 Misfire Detected"),
    ("P030A", "Ignition A Control Signal Circuit/Open"),
    ("P030B", "Ignition A Control Signal Circuit Low"),
    ("P030C", "Ignition A Control Signal Circuit High"),
    ("P030D", "Ignition B Control Signal Circuit/Open"),
    ("P030E", "Ignition B Control Signal Circuit Low"),
    ("P030F", "Ignition B Control Signal Circuit High"),
    ("P0310", "Cylinder 10 Misfire Detected"),
    ("P0311", "Cylinder 11 Misfire Detected"),
    ("P0312", "Cylinder 12 Misfire Detected"),
    ("P0313", "Misfire Detected with Low Fuel"),
    ("P0314", "Single Cylinder Misfire (Cylinder Not Specified)"),
    ("P0315", "Crankshaft Position System Variation Not Learned"),
    ("P0316", "Engine Misfire Detected on Startup (First 1000 Revolutions)"),
    ("P0317", "Rough Road Hardware Not Present"),
    ("P0318", "Rough Road Sensor A Signal Circuit"),
    ("P0319", "Rough Road Sensor B Signal Circuit"),
    ("P031A", "Ignition C Control Signal Circuit/Open"),
    ("P031B", "Ignition C Control Signal Circuit Low"),
    ("P031C", "Ignition C Control Signal Circuit High"),
    ("P031D", "Ignition D Control Signal Circuit/Open"),
    ("P031E", "Ignition D Control Signal Circuit Low"),
    ("P031F", "Ignition D Control Signal Circuit High"),
    ("P0320", "Ignition/Distributor Engine Speed Input Circuit"),
    ("P0321", "Ignition/Distributor Engine Speed Input Circuit Range/Performance"),
    ("P0322", "Ignition/Distributor Engine Speed Input Circuit No Signal"),
    ("P0323", "Ignition/Distributor Engine Speed Input Circuit Intermittent"),
    ("P0324", "Knock/Combustion Vibration Control System Error"),
    ("P0325", "Knock sensor 1 circuit malfunction (bank 1 or single sensor)"),
    ("P0326", "Knock/Combustion Vibration Sensor A Circuit Range/Performance"),
    ("P0327", "Knock/Combustion Vibration Sensor A Circuit Low"),
    ("P0328", "Knock/Combustion Vibration Sensor A Circuit High"),
    ("P0329", "Knock/Combustion Vibration Sensor A Circuit Intermittent"),
    ("P032A", "Knock/Combustion Vibration Sensor C Circuit"),
    ("P032B", "Knock/Combustion Vibration Sensor C Circuit Range/Performance"),
    ("P032C", "Knock/Combustion Vibration Sensor C Circuit Low"),
    ("P032D", "Knock/Combustion Vibration Sensor C Circuit High"),
    ("P032E", "Knock/Combustion Vibration Sensor C Circuit Intermittent"),
    ("P032F", "Combustion Engine Producing Insufficient Torque"),
    ("P0330", "Knock/Combustion Vibration Sensor B Circuit"),
    ("P0331", "Knock/Combustion Vibration Sensor B Circuit Range/Performance"),
    ("P0332", "Knock/Combustion Vibration Sensor B Circuit Low"),
    ("P0333", "Knock/Combustion Vibration Sensor B Circuit High"),
    ("P0334", "Knock/Combustion Vibration Sensor B Circuit Intermittent"),
    ("P0335", "Crankshaft position sensor A circuit malfunction"),
    ("P0336", "Crankshaft Position Sensor A Circuit Range/Performance"),
    ("P0337", "Crankshaft Position Sensor A Circuit Low"),
    ("P0338", "Crankshaft Position Sensor A Circuit High"),
    ("P0339", "Crankshaft Position Sensor A Circuit Intermittent"),
    ("P033A", "Knock/Combustion Vibration Sensor D Circuit"),
    ("P033B", "Knock/Combustion Vibration Sensor D Circuit Range/Performance"),
    ("P033C", "Knock/Combustion Vibration Sensor D Circuit Low"),
    ("P033D", "Knock/Combustion Vibration Sensor D Circuit High"),
    ("P033E", "Knock/Combustion Vibration Sensor D Circuit Intermittent"),
    ("P033F", "Crankshaft/Camshaft Loss Of Synchronization"),
    ("P0340", "Camshaft position sensor A circuit malfunction (bank 1 or single sensor)"),
    ("P0341", "Camshaft Position Sensor A Circuit Range/Performance Bank 1 or Single Sensor"),
    ("P0342", "Camshaft Position Sensor A Circuit Low Bank 1 or Single Sensor"),
    ("P0343", "Camshaft Position Sensor A Circuit High Bank 1 or Single Sensor"),
    ("P0344", "Camshaft Position Sensor A Circuit Intermittent Bank 1 or Single Sensor"),
    ("P0345", "Camshaft Position Sensor A Circuit Bank 2"),
    ("P0346", "Camshaft Position Sensor A Circuit Range/Performance Bank 2"),
    ("P0347", "Camshaft Position Sensor A Circuit Low Bank 2"),
    ("P0348", "Camshaft Position Sensor A Circuit High Bank 2"),
    ("P0349", "Camshaft Position Sensor A Circuit Intermittent Bank 2"),
    ("P034A", "Crankshaft Position Sensor - Crankshaft Start Position Incorrect"),
    ("P034B", "Crankshaft Position Sensor - Crankshaft Direction Incorrect"),
    ("P034C", "Ion Sense System Performance"),
    ("P0350", "Ignition coil primary/secondary circuit malfunction"),
    ("P0351", "Ignition coil A primary/secondary circuit malfunction"),
    ("P0352", "Ignition coil B primary/secondary circuit malfunction"),
    ("P0353", "Ignition coil C primary/secondary circuit malfunction"),
    ("P0354", "Ignition coil D primary/secondary circuit malfunction"),
    ("P0355", "Ignition Coil E Primary Control Circuit/Open"),
    ("P0356", "Ignition Coil F Primary Control Circuit/Open"),
    ("P0357", "Ignition Coil G Primary Control Circuit/Open"),
    ("P0358", "Ignition Coil H Primary Control Circuit/Open"),
    ("P0359", "Ignition Coil I Primary Control Circuit/Open"),
    ("P035A", "Ignition E Control Signal Circuit/Open"),
    ("P035B", "Ignition E Control Signal Circuit Low"),
    ("P035C", "Ignition E Control Signal Circuit High"),
    ("P035D", "Ignition F Control Signal Circuit/Open"),
    ("P035E", "Ignition F Control Signal Circuit Low"),
    ("P035F", "Ignition F Control Signal Circuit High"),
    ("P0360", "Ignition Coil J Primary Control Circuit/Open"),
    ("P0361", "Ignition Coil K Primary Control Circuit/Open"),
    ("P0362", "Ignition Coil L Primary Control Circuit/Open"),
    ("P0363", "Misfire Detected - Fueling Disabled"),
    ("P0364", "DC/AC Converter Control Module Control Circuit Range/Performance"),
    ("P0365", "Camshaft Position Sensor B Circuit Bank 1"),
    ("P0366", "Camshaft Position Sensor B Circuit Range/Performance Bank 1"),
    ("P0367", "Camshaft Position Sensor B Circuit Low Bank 1"),
    ("P0368", "Camshaft Position Sensor B Circuit High Bank 1"),
    ("P0369", "Camshaft Position Sensor B Circuit Intermittent Bank 1"),
    ("P036A", "Ignition G Control Signal Circuit/Open"),
    ("P036B", "Ignition G Control Signal Circuit Low"),
    ("P036C", "Ignition G Control Signal Circuit High"),
    ("P036D", "Ignition H Control Signal Circuit/Open"),
    ("P036E", "Ignition H Control Signal Circuit Low"),
    ("P036F", "Ignition H Control Signal Circuit High"),
    ("P0370", "Timing Reference High Resolution Signal A"),
    ("P0371", "Timing Reference High Resolution Signal A Too Many Pulses"),
    ("P0372", "Timing Reference High Resolution Signal A Too Few Pulses"),
    ("P0373", "Timing Reference High Resolution Signal A Intermittent/Erratic Pulses"),
    ("P0374", "Timing Reference High Resolution Signal A No Pulses"),
    ("P0375", "Timing Reference High Resolution Signal B"),
    ("P0376", "Timing Reference High Resolution Signal B Too Many Pulses"),
    ("P0377", "Timing Reference High Resolution Signal B Too Few Pulses"),
    ("P0378", "Timing Reference High Resolution Signal B Intermittent/Erratic Pulses"),
    ("P0379", "Timing Reference High Resolution Signal B No Pulses"),
    ("P037A", "Glow Plug/Heater Indicator Control Circuit Low"),
    ("P037B", "Glow Plug/Heater Indicator Control Circuit High"),
    ("P037C", "Cold Start Camshaft Profile System Performance"),
    ("P037D", "Glow Plug Sense Circuit"),
    ("P037E", "Glow Plug Sense Circuit Low"),
    ("P037F", "Glow Plug Sense Circuit High"),
    ("P0380", "Glow Plug/Heater Circuit A"),
    ("P0381", "Glow Plug/Heater Indicator Control Circuit/Open"),
    ("P0382", "Glow Plug/Heater Circuit B"),
    ("P0383", "Glow Plug Control Module 1 Control Circuit Low"),
    ("P0384", "Glow Plug Control Module 1 Control Circuit High"),
    ("P0385", "Crankshaft Position Sensor B Circuit"),
    ("P0386", "Crankshaft Position Sensor B Circuit Range/Performance"),
    ("P0387", "Crankshaft Position Sensor B Circuit Low"),
    ("P0388", "Crankshaft Position Sensor B Circuit High"),
    ("P0389", "Crankshaft Position Sensor B Circuit Intermittent"),
    ("P038A", "Ignition I Control Signal Circuit/Open"),
    ("P038B", "Ignition I Control Signal Circuit Low"),
    ("P038C", "Ignition I Control Signal Circuit High"),
    ("P038D", "Ignition J Control Signal Circuit/Open"),
    ("P038E", "Ignition J Control Signal Circuit Low"),
    ("P038F", "Ignition J Control Signal Circuit High"),
    ("P0390", "Camshaft Position Sensor B Circuit Bank 2"),
    ("P0391", "Camshaft Position Sensor B Circuit Range/Performance Bank 2"),
    ("P0392", "Camshaft Position Sensor B Circuit Low Bank 2"),
    ("P0393", "Camshaft Position Sensor B Circuit High Bank 2"),
    ("P0394", "Camshaft Position Sensor B Circuit Intermittent Bank 2"),
    ("P0395", "Cylinder 1 Pressure Sensor Circuit"),
    ("P0396", "Cylinder 1 Pressure Sensor Circuit Range/Performance"),
    ("P0397", "Cylinder 1 Pressure Sensor Circuit Low"),
    ("P0398", "Cylinder 1 Pressure Sensor Circuit High"),
    ("P0399", "Cylinder 1 Pressure Sensor Circuit Intermittent/Erratic"),
    ("P039A", "Cylinder 1 Pressure Too Low"),
    ("P039B", "Cylinder 1 Pressure Too High"),
    ("P039C", "Cylinder 1 Pressure Variation Low"),
    ("P039D", "Cylinder 1 Pressure Variation High"),
    ("P039E", "Cylinder 1 Combustion Performance"),
    ("P039F", "Cylinder 2 Pressure Sensor Circuit"),
    ("P03A0", "Cylinder 2 Pressure Sensor Circuit Range/Performance"),
    ("P03A1", "Cylinder 2 Pressure Sensor Circuit Low"),
    ("P03A2", "Cylinder 2 Pressure Sensor Circuit High"),
    ("P03A3", "Cylinder 2 Pressure Sensor Circuit Intermittent/Erratic"),
    ("P03A4", "Cylinder 2 Pressure Too Low"),
    ("P03A5", "Cylinder 2 Pressure Too High"),
    ("P03A6", "Cylinder 2 Pressure Variation Low"),
    ("P03A7", "Cylinder 2 Pressure Variation High"),
    ("P03A8", "Cylinder 2 Combustion Performance"),
    ("P03A9", "Cylinder 3 Pressure Sensor Circuit"),
    ("P03AA", "Cylinder 3 Pressure Sensor Circuit Range/Performance"),
    ("P03AB", "Cylinder 3 Pressure Sensor Circuit Low"),
    ("P03AC", "Cylinder 3 Pressure Sensor Circuit High"),
    ("P03AD", "Cylinder 3 Pressure Sensor Circuit Intermittent/Erratic"),
    ("P03AE", "Cylinder 3 Pressure Too Low"),
    ("P03AF", "Cylinder 3 Pressure Too High"),
    ("P03B0", "Cylinder 3 Pressure Variation Low"),
    ("P03B1", "Cylinder 3 Pressure Variation High"),
    ("P03B2", "Cylinder 3 Combustion Performance"),
    ("P03B3", "Cylinder 4 Pressure Sensor Circuit"),
    ("P03B4", "Cylinder 4 Pressure Sensor Circuit Range/Performance"),
    ("P03B5", "Cylinder 4 Pressure Sensor Circuit Low"),
    ("P03B6", "Cylinder 4 Pressure Sensor Circuit High"),
    ("P03B7", "Cylinder 4 Pressure Sensor Circuit Intermittent/Erratic"),
    ("P03B8", "Cylinder 4 Pressure Too Low"),
    ("P03B9", "Cylinder 4 Pressure Too High"),
    ("P03BA", "Cylinder 4 Pressure Variation Low"),
    ("P03BB", "Cylinder 4 Pressure Variation High"),
    ("P03BC", "Cylinder 4 Combustion Performance"),
    ("P03BD", "Cylinder 5 Pressure Sensor Circuit"),
    ("P03BE", "Cylinder 5 Pressure Sensor Circuit Range/Performance"),
    ("P03BF", "Cylinder 5 Pressure Sensor Circuit Low"),
    ("P03C0", "Cylinder 5 Pressure Sensor Circuit High"),
    ("P03C1", "Cylinder 5 Pressure Sensor Circuit Intermittent/Erratic"),
    ("P03C2", "Cylinder 5 Pressure Too Low"),
    ("P03C3", "Cylinder 5 Pressure Too High"),
    ("P03C4", "Cylinder 5 Pressure Variation Low"),
    ("P03C5", "Cylinder 5 Pressure Variation High"),
    ("P03C6", "Cylinder 5 Combustion Performance"),
    ("P03C7", "Cylinder 6 Pressure Sensor Circuit"),
    ("P03C8", "Cylinder 6 Pressure Sensor Circuit Range/Performance"),
    ("P03C9", "Cylinder 6 Pressure Sensor Circuit Low"),
    ("P03CA", "Cylinder 6 Pressure Sensor Circuit High"),
    ("P03CB", "Cylinder 6 Pressure Sensor Circuit Intermittent/Erratic"),
    ("P03CC", "Cylinder 6 Pressure Too Low"),
    ("P03CD", "Cylinder 6 Pressure Too High"),
    ("P03CE", "Cylinder 6 Pressure Variation Low"),
    ("P03CF", "Cylinder 6 Pressure Variation High"),
    ("P03D0", "Cylinder 6 Combustion Performance"),
    ("P03D1", "Cylinder 7 Pressure Sensor Circuit"),
    ("P03D2", "Cylinder 7 Pressure Sensor Circuit Range/Performance"),
    ("P03D3", "Cylinder 7 Pressure Sensor Circuit Low"),
    ("P03D4", "Cylinder 7 Pressure Sensor Circuit High"),
    ("P03D5", "Cylinder 7 Pressure Sensor Circuit Intermittent/Erratic"),
    ("P03D6", "Cylinder 7 Pressure Too Low"),
    ("P03D7", "Cylinder 7 Pressure Too High"),
    ("P03D8", "Cylinder 7 Pressure Variation Low"),
    ("P03D9", "Cylinder 7 Pressure Variation High"),
    ("P03DA", "Cylinder 7 Combustion Performance"),
    ("P03DB", "Cylinder 8 Pressure Sensor Circuit"),
    ("P03DC", "Cylinder 8 Pressure Sensor Circuit Range/Performance"),
    ("P03DD", "Cylinder 8 Pressure Sensor Circuit Low"),
    ("P03DE", "Cylinder 8 Pressure Sensor Circuit High"),
    ("P03DF", "Cylinder 8 Pressure Sensor Circuit Intermittent/Erratic"),
    ("P03E0", "Cylinder 8 Pressure Too Low"),
    ("P03E1", "Cylinder 8 Pressure Too High"),
    ("P03E2", "Cylinder 8 Pressure Variation Low"),
    ("P03E3", "Cylinder 8 Pressure Variation High"),
    ("P03E4", "Cylinder 8 Combustion Performance"),
    ("P03E5", "A Camshaft Position Actuator Position Sensor C Circuit Bank 1"),
    ("P03E6", "A Camshaft Position Actuator Position Sensor C Range/Performance Bank 1"),
    ("P03E7", "A Camshaft Position Actuator Position Sensor C Circuit Low Bank 1"),
    ("P03E8", "A Camshaft Position Actuator Position Sensor C Circuit High Bank 1"),
    ("P03E9", "A Camshaft Profile Actuator Position Sensor A Exceeded Learning Limit"),
    ("P03EA", "A Camshaft Profile Actuator Position Sensor B Exceeded Learning Limit"),
    ("P03EB", "A Camshaft Profile Actuator Position Sensor C Exceeded Learning Limit"),
    ("P03EC", "A Camshaft Profile Actuator C Control Circuit/Open Bank 1"),
    ("P03ED", "A Camshaft Profile Actuator C Control Circuit Low Bank 1"),
    ("P03EE", "A Camshaft Profile Actuator C Control Circuit High Bank 1"),
    ("P03EF", "A Camshaft Profile Actuator C Control Performance/Stuck Off Bank 1"),
    ("P03F0", "A Camshaft Profile Actuator C Control Stuck On Bank 1"),
    ("P03F1", "B Camshaft Profile Actuator C Control Circuit/Open Bank 1"),
    ("P03F2", "B Camshaft Profile Actuator C Control Circuit Low Bank 1"),
    ("P03F3", "B Camshaft Profile Actuator C Control Circuit High Bank 1"),
    ("P03F4", "B Camshaft Profile Actuator C Control Performance/Stuck Off Bank 1"),
    ("P03F5", "B Camshaft Profile Actuator C Control Stuck On Bank 1"),
    ("P03F6", "B Camshaft Position Actuator Position Sensor C Circuit Bank 1"),
    ("P03F7", "B Camshaft Position Actuator Position Sensor C Range/Performance Bank 1"),
    ("P03F8", "B Camshaft Position Actuator Position Sensor C Circuit Low Bank 1"),
    ("P03F9", "B Camshaft Position Actuator Position Sensor C Circuit High Bank 1"),
    ("P03FA", "Ignition K Control Signal Circuit/Open"),
    ("P03FB", "Ignition K Control Signal Circuit Low"),
    ("P03FC", "Ignition K Control Signal Circuit High"),
    ("P03FD", "Ignition L Control Signal Circuit/Open"),
    ("P03FE", "Ignition L Control Signal Circuit Low"),
    ("P03FF", "Ignition L Control Signal Circuit High"),
    ("P0400", "Exhaust gas recirculation flow malfunction"),
    ("P0401", "Exhaust gas recirculation flow insufficient detected"),
    ("P0402", "Exhaust gas recirculation flow excessive detected"),
    ("P0403", "EGR A Control Circuit/Open"),
    ("P0404", "EGR A Control Circuit Range/Performance"),
    ("P0405", "EGR Sensor A Circuit Low"),
    ("P0406", "EGR Sensor A Circuit High"),
    ("P0407", "EGR Sensor B Circuit Low"),
    ("P0408", "EGR Sensor B Circuit High"),
    ("P0409", "EGR Sensor A Circuit"),
    ("P040A", "EGR Temperature Sensor A Circuit"),
    ("P040B", "EGR Temperature Sensor A Circuit Range/Performance"),
    ("P040C", "EGR Temperature Sensor A Circuit Low"),
    ("P040D", "EGR Temperature Sensor A Circuit High"),
    ("P040E", "EGR Temperature Sensor A Circuit Intermittent/Erratic"),
    ("P040F", "EGR Temperature Sensor A/B Correlation"),
    ("P0410", "AIR System A"),
    ("P0411", "AIR System A Incorrect Flow Detected"),
    ("P0412", "AIR System Switching Valve A Circuit"),
    ("P0413", "AIR System Switching Valve A Circuit Open"),
    ("P0414", "AIR System Switching Valve A Circuit Shorted"),
    ("P0415", "AIR System Switching Valve B Circuit"),
    ("P0416", "AIR System Switching Valve B Circuit Open"),
    ("P0417", "AIR System Switching Valve B Circuit Shorted"),
    ("P0418", "AIR System Control A Circuit"),
    ("P0419", "AIR System Control B Circuit"),
    ("P041A", "EGR Temperature Sensor B Circuit"),
    ("P041B", "EGR Temperature Sensor B Circuit Range/Performance"),
    ("P041C", "EGR Temperature Sensor B Circuit Low"),
    ("P041D", "EGR Temperature Sensor B Circuit High"),
    ("P041E", "EGR Temperature Sensor B Circuit Intermittent/Erratic"),
    ("P041F", "AIR System Switching Valve A Circuit Low"),
    ("P0420", "Catalyst system efficiency below threshold (bank 1)"),
    ("P0421", "Catalyst 1 Efficiency Below Threshold Bank 1"),
    ("P0422", "Catalyst 2 Efficiency Below Threshold Bank 1"),
    ("P0423", "Heated Catalyst Efficiency Below Threshold Bank 1"),
    ("P0424", "Heated Catalyst Temperature Below Threshold Bank 1"),
    ("P0425", "Catalyst Temperature Sensor Circuit Bank 1 Sensor 1"),
    ("P0426", "Catalyst Temperature Sensor Circuit Range/Performance Bank 1 Sensor 1"),
    ("P0427", "Catalyst Temperature Sensor Circuit Low Bank 1 Sensor 1"),
    ("P0428", "Catalyst Temperature Sensor Circuit High Bank 1 Sensor 1"),
    ("P0429", "Catalyst Heater Control Circuit/Open Bank 1"),
    ("P042A", "Catalyst Temperature Sensor Circuit Bank 1 Sensor 2"),
    ("P042B", "Catalyst Temperature Sensor Circuit Range/Performance Bank 1 Sensor 2"),
    ("P042C", "Catalyst Temperature Sensor Circuit Low Bank 1 Sensor 2"),
    ("P042D", "Catalyst Temperature Sensor Circuit High Bank 1 Sensor 2"),
    ("P042E", "EGR A Control Stuck Open"),
    ("P042F", "EGR A Control Stuck Closed"),
    ("P0430", "Catalyst system efficiency below threshold (bank 2)"),
    ("P0431", "Catalyst 1 Efficiency Below Threshold Bank 2"),
    ("P0432", "Catalyst 2 Efficiency Below Threshold Bank 2"),
    ("P0433", "Heated Catalyst Efficiency Below Threshold Bank 2"),
    ("P0434", "Heated Catalyst Temperature Below Threshold Bank 2"),
    ("P0435", "Catalyst Temperature Sensor Circuit Bank 2 Sensor 1"),
    ("P0436", "Catalyst Temperature Sensor Circuit Range/Performance Bank 2 Sensor 1"),
    ("P0437", "Catalyst Temperature Sensor Circuit Low Bank 2 Sensor 1"),
    ("P0438", "Catalyst Temperature Sensor Circuit High Bank 2 Sensor 1"),
    ("P0439", "Catalyst Heater Control Circuit/Open Bank 2"),
    ("P043A", "Catalyst Temperature Sensor Circuit Bank 2 Sensor 2"),
    ("P043B", "Catalyst Temperature Sensor Circuit Range/Performance Bank 2 Sensor 2"),
    ("P043C", "Catalyst Temperature Sensor Circuit Low Bank 2 Sensor 2"),
    ("P043D", "Catalyst Temperature Sensor Circuit High Bank 2 Sensor 2"),
    ("P043E", "EVAP System Leak Detection Reference Orifice Low Flow"),
    ("P043F", "EVAP System Leak Detection Reference Orifice High Flow"),
    ("P0440", "Evaporative emission control system malfunction"),
    ("P0441", "Evaporative emission control system incorrect purge flow"),
    ("P0442", "Evaporative emission control system leak detected (small leak)"),
    ("P0443", "Evaporative emission control system purge control valve circuit"),
    ("P0444", "EVAP System Purge Control Valve A Circuit Open"),
    ("P0445", "EVAP System Purge Control Valve A Circuit Shorted"),
    ("P0446", "Evaporative emission control system vent control circuit"),
    ("P0447", "EVAP System Vent Control Circuit Open"),
    ("P0448", "EVAP System Vent Control Circuit Shorted"),
    ("P0449", "EVAP System Vent Valve Control Circuit/Open"),
    ("P044A", "EGR Sensor C Circuit"),
    ("P044B", "EGR Sensor C Circuit Range/Performance"),
    ("P044C", "EGR Sensor C Circuit Low"),
    ("P044D", "EGR Sensor C Circuit High"),
    ("P044E", "EGR Sensor C Circuit Intermittent/Erratic"),
    ("P044F", "AIR System Switching Valve A Circuit High"),
    ("P0450", "EVAP System Pressure Sensor/Switch A Circuit"),
    ("P0451", "EVAP System Pressure Sensor/Switch A Circuit Range/Performance"),
    ("P0452", "EVAP System Pressure Sensor/Switch A Circuit Low"),
    ("P0453", "EVAP System Pressure Sensor/Switch A Circuit High"),
    ("P0454", "EVAP System Pressure Sensor/Switch A Circuit Intermittent"),
    ("P0455", "Evaporative emission control system leak detected (large leak)"),
    ("P0456", "Evaporative emission control system leak detected (very small leak)"),
    ("P0457", "EVAP System Leak Detected (fuel cap loose/off)"),
    ("P0458", "EVAP System Purge Control Valve A Circuit Low"),
    ("P0459", "EVAP System Purge Control Valve A Circuit High"),
    ("P045A", "EGR B Control Circuit"),
    ("P045B", "EGR B Control Circuit Range/Performance"),
    ("P045C", "EGR B Control Circuit Low"),
    ("P045D", "EGR B Control Circuit High"),
    ("P045E", "EGR B Control Stuck Open"),
    ("P045F", "EGR B Control Stuck Closed"),
    ("P0460", "Fuel Level Sensor A Circuit"),
    ("P0461", "Fuel Level Sensor A Circuit Range/Performance"),
    ("P0462", "Fuel Level Sensor A Circuit Low"),
    ("P0463", "Fuel Level Sensor A Circuit High"),
    ("P0464", "Fuel Level Sensor A Circuit Intermittent"),
    ("P0465", "EVAP Purge Flow Sensor Circuit"),
    ("P0466", "EVAP Purge Flow Sensor Circuit Range/Performance"),
    ("P0467", "EVAP Purge Flow Sensor Circuit Low"),
    ("P0468", "EVAP Purge Flow Sensor Circuit High"),
    ("P0469", "EVAP Purge Flow Sensor Circuit Intermittent"),
    ("P046A", "Catalyst Temperature Sensor 1/2 Correlation Bank 1"),
    ("P046B", "Catalyst Temperature Sensor 1/2 Correlation Bank 2"),
    ("P046C", "EGR Sensor A Circuit Range/Performance"),
    ("P046D", "EGR Sensor A Circuit Intermittent/Erratic"),
    ("P046E", "EGR Sensor B Circuit Range/Performance"),
    ("P046F", "EGR Sensor B Circuit Intermittent/Erratic"),
    ("P0470", "Exhaust Pressure Sensor A Circuit"),
    ("P0471", "Exhaust Pressure Sensor A Circuit Range/Performance"),
    ("P0472", "Exhaust Pressure Sensor A Circuit Low"),
    ("P0473", "Exhaust Pressure Sensor A Circuit High"),
    ("P0474", "Exhaust Pressure Sensor A Circuit Intermittent/Erratic"),
    ("P0475", "Exhaust Pressure Control Valve A"),
    ("P0476", "Exhaust Pressure Control Valve A Range/Performance"),
    ("P0477", "Exhaust Pressure Control Valve A Low"),
    ("P0478", "Exhaust Pressure Control Valve A High"),
    ("P0479", "Exhaust Pressure Control Valve A Intermittent"),
    ("P047A", "Exhaust Pressure Sensor B Circuit"),
    ("P047B", "Exhaust Pressure Sensor B Circuit Range/Performance"),
    ("P047C", "Exhaust Pressure Sensor B Circuit Low"),
    ("P047D", "Exhaust Pressure Sensor B Circuit High"),
    ("P047E", "Exhaust Pressure Sensor B Circuit Intermittent/Erratic"),
    ("P047F", "Exhaust Pressure Control Valve A Stuck Open"),
    ("P0480", "Fan 1 Control Circuit"),
    ("P0481", "Fan 2 Control Circuit"),
    ("P0482", "Fan 3 Control Circuit"),
    ("P0483", "Fan Rationality Check"),
    ("P0484", "Fan Circuit Current High"),
    ("P0485", "Fan Power/Ground Circuit"),
    ("P0486", "EGR Sensor B Circuit"),
    ("P0487", "EGR Throttle Control Circuit A/Open"),
    ("P0488", "EGR Throttle Control Circuit A Range/Performance"),
    ("P0489", "EGR A Control Circuit Low"),
    ("P048A", "Exhaust Pressure Control Valve A Stuck Closed"),
    ("P048B", "Exhaust Pressure Control Valve A Position Sensor/Switch Circuit"),
    ("P048C", "Exhaust Pressure Control Valve A Position Sensor/Switch Circuit Range/Performance"),
    ("P048D", "Exhaust Pressure Control Valve A Position Sensor/Switch Circuit Low"),
    ("P048E", "Exhaust Pressure Control Valve A Position Sensor/Switch Circuit High"),
    ("P048F", "Exhaust Pressure Control Valve A Position Sensor/Switch Circuit Intermittent/Erratic"),
    ("P0490", "EGR A Control Circuit High"),
    ("P0491", "AIR System Insufficient Flow Bank 1"),
    ("P0492", "AIR System Insufficient Flow Bank 2"),
    ("P0493", "Fan Overspeed"),
    ("P0494", "Fan 1 Underspeed"),
    ("P0495", "Fan 1 Overspeed"),
    ("P0496", "EVAP System High Purge Flow"),
    ("P0497", "EVAP System Low Purge Flow"),
    ("P0498", "EVAP System Vent Valve Control Circuit Low"),
    ("P0499", "EVAP System Vent Valve Control Circuit High"),
    ("P049A", "EGR B Flow"),
    ("P049B", "EGR B Flow Insufficient Detected"),
    ("P049C", "EGR B Flow Excessive Detected"),
    ("P049D", "EGR A Control Position Exceeded Learning Limit"),
    ("P049E", "EGR B Control Position Exceeded Learning Limit"),
    ("P049F", "Exhaust Pressure Control Valve B"),
    ("P04A0", "Exhaust Pressure Control Valve B Range/Performance"),
    ("P04A1", "Exhaust Pressure Control Valve B Low"),
    ("P04A2", "Exhaust Pressure Control Valve B High"),
    ("P04A3", "Exhaust Pressure Control Valve B Intermittent"),
    ("P04A4", "Exhaust Pressure Control Valve B Stuck Open"),
    ("P04A5", "Exhaust Pressure Control Valve B Stuck Closed"),
    ("P04A6", "Exhaust Pressure Control Valve B Position Sensor/Switch Circuit"),
    ("P04A7", "Exhaust Pressure Control Valve B Position Sensor/Switch Circuit Range/Performance"),
    ("P04A8", "Exhaust Pressure Control Valve B Position Sensor/Switch Circuit Low"),
    ("P04A9", "Exhaust Pressure Control Valve B Position Sensor/Switch Circuit High"),
    ("P04AA", "Exhaust Pressure Control Valve B Position Sensor/Switch Circuit Intermittent/Erratic"),
    ("P04AB", "EVAP System Purge Control Valve B Circuit/Open"),
    ("P04AC", "EVAP System Purge Control Valve B Circuit Low"),
    ("P04AD", "EVAP System Purge Control Valve B Circuit High"),
    ("P04AE", "EVAP System Purge Control Valve B Performance/Stuck Open"),
    ("P04AF", "EVAP System Purge Control Valve B Stuck Closed"),
    ("P04B0", "Refueling Vapor Control Valve Circuit/Open"),
    ("P04B1", "Refueling Vapor Control Valve Circuit Low"),
    ("P04B2", "Refueling Vapor Control Valve Circuit High"),
    ("P04B3", "Refueling Vapor Control Valve Performance/Stuck Open"),
    ("P04B4", "Refueling Vapor Control Valve Stuck Closed"),
    ("P04B5", "Fuel Fill Door Stuck Open"),
    ("P04B6", "Fuel Fill Door Stuck Closed"),
    ("P04B7", "Fuel Fill Door Position Sensor/Switch Circuit Intermittent/Erratic"),
    ("P04B8", "Fuel Fill Door Position Sensor/Switch Circuit"),
    ("P04B9", "Fuel Fill Door Position Sensor/Switch Circuit Low"),
    ("P04BA", "Fuel Fill Door Position Sensor/Switch Circuit High"),
    ("P04BB", "Fuel Fill Door Lock Control Circuit/Open"),
    ("P04BC", "Fuel Fill Door Lock Control Range/Performance"),
    ("P04BD", "Fuel Fill Door Lock Control Circuit Low"),
    ("P04BE", "Fuel Fill Door Lock Control Circuit High"),
    ("P04BF", "Fuel Fill Door Unlock Control Circuit/Open"),
    ("P04C0", "Fuel Fill Door Unlock Control Range/Performance"),
    ("P04C1", "Fuel Fill Door Unlock Control Circuit Low"),
    ("P04C2", "Fuel Fill Door Unlock Control Circuit High"),
    ("P04C3", "Fuel Fill Door Lock Position Sensor/Switch Circuit"),
    ("P04C4", "Fuel Fill Door Lock Position Sensor/Switch Circuit Range/Performance"),
    ("P04C5", "Fuel Fill Door Lock Position Sensor/Switch Circuit Low"),
    ("P04C6", "Fuel Fill Door Lock Position Sensor/Switch Circuit High"),
    ("P04C7", "Fuel Fill Door Lock Position Sensor/Switch Circuit Intermittent/Erratic"),
    ("P04C8", "Fuel Fill Door Open Request Sensor/Switch Circuit"),
    ("P04C9", "Fuel Fill Door Open Request Sensor/Switch Performance/Stuck Off"),
    ("P04CA", "Fuel Fill Door Open Request Sensor/Switch Circuit Low"),
    ("P04CB", "Fuel Fill Door Open Request Sensor/Switch Circuit High"),
    ("P04CC", "Fuel Fill Door Open Request Sensor/Switch Circuit Intermittent/Erratic"),
    ("P04CD", "Fuel Fill Door Open Request Sensor/Switch Stuck On"),
    ("P04CE", "EGR Temperature Sensor C Circuit"),
    ("P04CF", "EGR Temperature Sensor C Circuit Range/Performance"),
    ("P04D0", "EGR Temperature Sensor C Circuit Low"),
    ("P04D1", "EGR Temperature Sensor C Circuit High"),
    ("P04D2", "EGR Temperature Sensor C Circuit Intermittent/Erratic"),
    ("P04D3", "Exhaust Brake Input Circuit"),
    ("P04D4", "Exhaust Brake Input Circuit Range/Performance"),
    ("P04D5", "Exhaust Brake Input Circuit Low"),
    ("P04D6", "Exhaust Brake Input Circuit High"),
    ("P04D7", "Exhaust Brake Input Circuit Intermittent/Erratic"),
    ("P04D8", "Excessive Time To Enter Closed Loop EGR Control"),
    ("P04D9", "Closed Loop EGR Control At Limit - Flow Too Low"),
    ("P04DA", "Closed Loop EGR Control At Limit - Flow Too High"),
    ("P04DB", "Crankcase Ventilation System Disconnected"),
    ("P04DC", "Fuel Fill Door Position Sensor/Switch Circuit Range/Performance"),
    ("P04DD", "Cold Start EGR A Flow Insufficient Detected"),
    ("P04DE", "Cold Start EGR A Flow Excessive Detected"),
    ("P04DF", "EVAP System Purge Control Valve A Performance/Stuck Open"),
    ("P04E0", "EVAP System Purge Control Valve A Stuck Closed"),
    ("P04E1", "Crankcase Ventilation Hose Connection Sensor Circuit"),
    ("P04E2", "Crankcase Ventilation Hose Connection Sensor Circuit Low"),
    ("P04E3", "Crankcase Ventilation Hose Connection Sensor Circuit High"),
    ("P04E4", "Crankcase Ventilation Hose Connection Sensor Circuit Intermittent/Erratic"),
    ("P04E5", "EGR Temperature Sensor D Circuit"),
    ("P04E6", "EGR Temperature Sensor D Circuit Range/Performance"),
    ("P04E7", "EGR Temperature Sensor D Circuit Low"),
    ("P04E8", "EGR Temperature Sensor D Circuit High"),
    ("P04E9", "EGR Temperature Sensor D Circuit Intermittent/Erratic"),
    ("P04EA", "EVAP System Small Leak Detected - Fuel Tank Side"),
    ("P04EB", "EVAP System Small Leak Detected - Fresh Air Side"),
    ("P04EC", "EVAP System Large Leak Detected - Fuel Tank Side"),
    ("P04ED", "EVAP System Large Leak Detected - Fresh Air Side"),
    ("P04EE", "EVAP System Very Small Leak Detected - Fuel Tank Side"),
    ("P04EF", "EVAP System Very Small Leak Detected - Fresh Air Side"),
    ("P04F0", "EVAP System High Load Purge Line A Performance"),
    ("P04F1", "EVAP System Purge Line Performance"),
    ("P04F2", "Catalyst Heater Supply Voltage Bank 1"),
    ("P04F3", "Catalyst Heater Supply Voltage Bank 2"),
    ("P04F4", "Catalyst Heater Circuit Low Bank 1"),
    ("P04F5", "Catalyst Heater Circuit Low Bank 2"),
    ("P04F6", "Catalyst Heater Circuit High Bank 1"),
    ("P04F7", "Catalyst Heater Circuit High Bank 2"),
    ("P04F8", "Catalyst Heater Circuit Intermittent Bank 1"),
    ("P04F9", "Catalyst Heater Circuit Intermittent Bank 2"),
    ("P04FA", "EGR A Control Temperature Too High"),
    ("P04FB", "Crankcase Ventilation Hose Connection Sensor Range/Performance"),
    ("P04FC", "Crankcase Ventilation System Performance"),
    ("P04FD", "EGR Actuator A Control Processor Performance"),
    ("P04FE", "Catalyst Heater Circuit Performance Bank 1"),
    ("P04FF", "Catalyst Heater Circuit Performance Bank 2"),
    ("P0500", "Vehicle speed sensor malfunction"),
    ("P0501", "Vehicle Speed Sensor A Circuit Range/Performance"),
    ("P0502", "Vehicle Speed Sensor A Circuit Low"),
    ("P0503", "Vehicle Speed Sensor A Circuit Intermittent/Erratic/High"),
    ("P0504", "Brake Switch A/B Correlation"),
    ("P0505", "Idle control system malfunction"),
    ("P0506", "Idle control system RPM lower than expected"),
    ("P0507", "Idle control system RPM higher than expected"),
    ("P0508", "Idle Air Control System Circuit Low"),
    ("P0509", "Idle Air Control System Circuit High"),
    ("P050A", "Cold Start Idle Control System Performance"),
    ("P050B", "Cold Start Ignition Timing Performance"),
    ("P050C", "Cold Start Engine Coolant Temperature Performance"),
    ("P050D", "Cold Start Rough Idle"),
    ("P050E", "Cold Start Engine Exhaust Temperature Too Low"),
    ("P050F", "Brake Assist Vacuum Too Low"),
    ("P0510", "Closed Throttle Position Switch"),
    ("P0511", "Idle Air Control Circuit"),
    ("P0512", "Starter Request Circuit"),
    ("P0513", "Incorrect Immobilizer Key"),
    ("P0514", "Battery Temperature Sensor Circuit Range/Performance"),
    ("P0515", "Battery Temperature Sensor Circuit"),
    ("P0516", "Battery Temperature Sensor Circuit Low"),
    ("P0517", "Battery Temperature Sensor Circuit High"),
    ("P0518", "Idle Air Control Circuit Intermittent"),
    ("P0519", "Idle Air Control System Performance"),
    ("P051A", "Crankcase Pressure Sensor A Circuit"),
    ("P051B", "Crankcase Pressure Sensor A Circuit Range/Performance"),
    ("P051C", "Crankcase Pressure Sensor A Circuit Low"),
    ("P051D", "Crankcase Pressure Sensor A Circuit High"),
    ("P051E", "Crankcase Pressure Sensor A Circuit Intermittent/Erratic"),
    ("P051F", "PCV Filter Restriction"),
    ("P0520", "Engine Oil Pressure Sensor/Switch A Circuit"),
    ("P0521", "Engine Oil Pressure Sensor/Switch A Range/Performance"),
    ("P0522", "Engine Oil Pressure Sensor/Switch A Low"),
    ("P0523", "Engine Oil Pressure Sensor/Switch A High"),
    ("P0524", "Engine Oil Pressure Too Low"),
    ("P0525", "Cruise Control Servo Control Circuit Range/Performance"),
    ("P0526", "Fan Speed Sensor Circuit"),
    ("P0527", "Fan Speed Sensor Circuit Range/Performance"),
    ("P0528", "Fan Speed Sensor Circuit No Signal"),
    ("P0529", "Fan Speed Sensor Circuit Intermittent"),
    ("P052A", "Cold Start A Camshaft Position Timing Over-Advanced Bank 1"),
    ("P052B", "Cold Start A Camshaft Position Timing Over-Retarded Bank 1"),
    ("P052C", "Cold Start A Camshaft Position Timing Over-Advanced Bank 2"),
    ("P052D", "Cold Start A Camshaft Position Timing Over-Retarded Bank 2"),
    ("P052E", "PCV Regulator Valve Performance"),
    ("P052F", "Glow Plug Control Module 1 System Voltage"),
    ("P0530", "A/C Refrigerant Pressure Sensor A Circuit"),
    ("P0531", "A/C Refrigerant Pressure Sensor A Circuit Range/Performance"),
    ("P0532", "A/C Refrigerant Pressure Sensor A Circuit Low"),
    ("P0533", "A/C Refrigerant Pressure Sensor A Circuit High"),
    ("P0534", "A/C Refrigerant Charge Loss"),
    ("P0535", "A/C Evaporator Temperature Sensor Circuit"),
    ("P0536", "A/C Evaporator Temperature Sensor Circuit Range/Performance"),
    ("P0537", "A/C Evaporator Temperature Sensor Circuit Low"),
    ("P0538", "A/C Evaporator Temperature Sensor Circuit High"),
    ("P0539", "A/C Evaporator Temperature Sensor Circuit Intermittent"),
    ("P053A", "PCV Heater A Control Circuit/Open"),
    ("P053B", "PCV Heater A Control Circuit Low"),
    ("P053C", "PCV Heater A Control Circuit High"),
    ("P053D", "PCV Heater A Performance"),
    ("P053E", "Crankcase Pressure Too High"),
    ("P053F", "Cold Start Fuel Pressure Performance Bank 1"),
    ("P0540", "Intake Air Heater A Circuit"),
    ("P0541", "Intake Air Heater A Circuit Low"),
    ("P0542", "Intake Air Heater A Circuit High"),
    ("P0543", "Intake Air Heater A Circuit Open"),
    ("P0544", "Exhaust Gas Temperature Sensor Circuit Bank 1 Sensor 1"),
    ("P0545", "Exhaust Gas Temperature Sensor Circuit Low Bank 1 Sensor 1"),
    ("P0546", "Exhaust Gas Temperature Sensor Circuit High Bank 1 Sensor 1"),
    ("P0547", "Exhaust Gas Temperature Sensor Circuit Bank 2 Sensor 1"),
    ("P0548", "Exhaust Gas Temperature Sensor Circuit Low Bank 2 Sensor 1"),
    ("P0549", "Exhaust Gas Temperature Sensor Circuit High Bank 2 Sensor 1"),
    ("P054A", "Cold Start B Camshaft Position Timing Over-Advanced Bank 1"),
    ("P054B", "Cold Start B Camshaft Position Timing Over-Retarded Bank 1"),
    ("P054C", "Cold Start B Camshaft Position Timing Over-Advanced Bank 2"),
    ("P054D", "Cold Start B Camshaft Position Timing Over-Retarded Bank 2"),
    ("P054E", "Idle Control System Fuel Quantity Lower Than Expected"),
    ("P054F", "Idle Control System Fuel Quantity Higher Than Expected"),
    ("P0550", "Power Steering Pressure Sensor/Switch Circuit"),
    ("P0551", "Power Steering Pressure Sensor/Switch Circuit Range/Performance"),
    ("P0552", "Power Steering Pressure Sensor/Switch Circuit Low"),
    ("P0553", "Power Steering Pressure Sensor/Switch Circuit High"),
    ("P0554", "Power Steering Pressure Sensor/Switch Circuit Intermittent"),
    ("P0555", "Brake Booster Pressure Sensor Circuit"),
    ("P0556", "Brake Booster Pressure Sensor Circuit Range/Performance"),
    ("P0557", "Brake Booster Pressure Sensor Circuit Low"),
    ("P0558", "Brake Booster Pressure Sensor Circuit High"),
    ("P0559", "Brake Booster Pressure Sensor Circuit Intermittent"),
    ("P055A", "Engine Oil Pressure Sensor/Switch B Circuit"),
    ("P055B", "Engine Oil Pressure Sensor/Switch B Range/Performance"),
    ("P055C", "Engine Oil Pressure Sensor/Switch B Low"),
    ("P055D", "Engine Oil Pressure Sensor/Switch B High"),
    ("P055E", "Oxygen Sensor Control Module System Voltage"),
    ("P055F", "Engine Oil Pressure Out of Range"),
    ("P0560", "System voltage malfunction"),
    ("P0561", "System Voltage Unstable"),
    ("P0562", "System voltage low"),
    ("P0563", "System voltage high"),
    ("P0564", "Cruise Control Multi-Function Input A Circuit"),
    ("P0565", "Cruise Control On Signal"),
    ("P0566", "Cruise Control Off Signal"),
    ("P0567", "Cruise Control Resume Signal"),
    ("P0568", "Cruise Control Set Signal"),
    ("P0569", "Cruise Control Coast Signal"),
    ("P056A", "Cruise Control Increase Distance Signal"),
    ("P056B", "Cruise Control Decrease Distance Signal"),
    ("P056C", "Cruise Control Cancel Signal"),
    ("P056D", "Reductant Control Module System Voltage"),
    ("P056E", "Cold Start Turbocharger/Supercharger Boost Control A Performance"),
    ("P056F", "Cold Start Turbocharger/Supercharger Boost Control B Performance"),
    ("P0570", "Cruise Control Accelerate Signal"),
    ("P0571", "Brake switch A circuit malfunction"),
    ("P0572", "Brake Switch A Circuit Low"),
    ("P0573", "Brake Switch A Circuit High"),
    ("P0574", "Cruise Control System Vehicle Speed Too High"),
    ("P0575", "Cruise Control Input Circuit"),
    ("P0576", "Cruise Control Input Circuit Low"),
    ("P0577", "Cruise Control Input Circuit High"),
    ("P0578", "Cruise Control Multi-Function Input A Circuit Stuck"),
    ("P0579", "Cruise Control Multi-Function Input A Circuit Range/Performance"),
    ("P057A", "Brake Pedal Position Sensor A Circuit/Open"),
    ("P057B", "Brake Pedal Position Sensor A Circuit Range/Performance"),
    ("P057C", "Brake Pedal Position Sensor A Circuit Low"),
    ("P057D", "Brake Pedal Position Sensor A Circuit High"),
    ("P057E", "Brake Pedal Position Sensor A Circuit Intermittent/Erratic"),
    ("P057F", "Battery A State of Charge Performance"),
    ("P0580", "Cruise Control Multi-Function Input A Circuit Low"),
    ("P0581", "Cruise Control Multi-Function Input A Circuit High"),
    ("P0582", "Cruise Control Vacuum Control Circuit/Open"),
    ("P0583", "Cruise Control Vacuum Control Circuit Low"),
    ("P0584", "Cruise Control Vacuum Control Circuit High"),
    ("P0585", "Cruise Control Multi-Function Input A/B Correlation"),
    ("P0586", "Cruise Control Vent Control Circuit/Open"),
    ("P0587", "Cruise Control Vent Control Circuit Low"),
    ("P0588", "Cruise Control Vent Control Circuit High"),
    ("P0589", "Cruise Control Multi-Function Input B Circuit"),
    ("P058A", "Battery Monitor Module Performance"),
    ("P058B", "Battery Monitor Module Current Monitoring Performance"),
    ("P058C", "Battery Monitor Module Temperature Monitoring Performance"),
    ("P058D", "Battery Monitor Module Voltage Monitoring Performance"),
    ("P058E", "Battery Monitor Module Temperature Too High"),
    ("P058F", "Battery Monitor Module Temperature Too Low"),
    ("P0590", "Cruise Control Multi-Function Input B Circuit Stuck"),
    ("P0591", "Cruise Control Multi-Function Input B Circuit Range/Performance"),
    ("P0592", "Cruise Control Multi-Function Input B Circuit Low"),
    ("P0593", "Cruise Control Multi-Function Input B Circuit High"),
    ("P0594", "Cruise Control Servo Control Circuit/Open"),
    ("P0595", "Cruise Control Servo Control Circuit Low"),
    ("P0596", "Cruise Control Servo Control Circuit High"),
    ("P0597", "Thermostat Heater Control Circuit/Open"),
    ("P0598", "Thermostat Heater Control Circuit Low"),
    ("P0599", "Thermostat Heater Control Circuit High"),
    ("P059A", "Active Grille Air Shutter A Position Sensor Circuit"),
    ("P059B", "Active Grille Air Shutter A Position Sensor Circuit Range/Performance"),
    ("P059C", "Active Grille Air Shutter A Position Sensor Circuit High"),
    ("P059D", "Active Grille Air Shutter A Position Sensor Circuit Low"),
    ("P059E", "Active Grille Air Shutter A Position Sensor Circuit Intermittent"),
    ("P059F", "Active Grille Air Shutter A Performance/Stuck Off"),
    ("P05A0", "Active Grille Air Shutter A Stuck On"),
    ("P05A1", "Active Grille Air Shutter A Position Sensor Minimum/Maximum Stop Performance"),
    ("P05A2", "Active Grille Air Shutter A Control Circuit/Open"),
    ("P05A3", "Active Grille Air Shutter A Control Circuit Range/Performance"),
    ("P05A4", "Active Grille Air Shutter A Control Circuit High"),
    ("P05A5", "Active Grille Air Shutter A Control Circuit Low"),
    ("P05A6", "Active Grille Air Shutter A Supply Voltage Circuit/Open"),
    ("P05A7", "Active Grille Air Shutter A Supply Voltage Circuit Low"),
    ("P05A8", "Active Grille Air Shutter A Supply Voltage Circuit High"),
    ("P05A9", "Active Grille Air Shutter B Position Sensor Circuit"),
    ("P05AA", "Active Grille Air Shutter B Position Sensor Circuit Range/Performance"),
    ("P05AB", "Active Grille Air Shutter B Position Sensor Circuit High"),
    ("P05AC", "Active Grille Air Shutter B Position Sensor Circuit Low"),
    ("P05AD", "Active Grille Air Shutter B Position Sensor Circuit Intermittent"),
    ("P05AE", "Active Grille Air Shutter B Performance/Stuck Off"),
    ("P05AF", "Active Grille Air Shutter B Stuck On"),
    ("P05B0", "Active Grille Air Shutter B Position Sensor Minimum/Maximum Stop Performance"),
    ("P05B1", "Active Grille Air Shutter B Control Circuit/Open"),
    ("P05B2", "Active Grille Air Shutter B Control Circuit Range/Performance"),
    ("P05B3", "Active Grille Air Shutter B Control Circuit High"),
    ("P05B4", "Active Grille Air Shutter B Control Circuit Low"),
    ("P05B5", "Active Grille Air Shutter B Supply Voltage Circuit/Open"),
    ("P05B6", "Active Grille Air Shutter B Supply Voltage Circuit Low"),
    ("P05B7", "Active Grille Air Shutter B Supply Voltage Circuit High"),
    ("P05B8", "Restraint Deployment Signal Circuit/Open"),
    ("P05B9", "Restraint Deployment Signal Circuit Low"),
    ("P05BA", "Restraint Deployment Signal Circuit High"),
    ("P05BB", "Restraints Deployed"),
    ("P05BC", "Stop-Start Mode Switch Circuit/Open"),
    ("P05BD", "Stop-Start Mode Switch Circuit Range/Performance"),
    ("P05BE", "Stop-Start Mode Switch Circuit Low"),
    ("P05BF", "Stop-Start Mode Switch Circuit High"),
    ("P05C0", "Active Grille Air Shutter Module A Over Temperature"),
    ("P05C1", "Active Grille Air Shutter Module B Over Temperature"),
    ("P05C2", "Engine Coolant Pressure Sensor Circuit"),
    ("P05C3", "Engine Coolant Pressure Sensor Circuit Range/Performance"),
    ("P05C4", "Engine Coolant Pressure Sensor Circuit Low"),
    ("P05C5", "Engine Coolant Pressure Sensor Circuit High"),
    ("P05C6", "Engine Coolant Pressure Sensor Circuit Intermittent/Erratic"),
    ("P05C7", "Economy Mode Switch Circuit/Open"),
    ("P05C8", "Economy Mode Switch Circuit Range/Performance"),
    ("P05C9", "Economy Mode Switch Circuit Low"),
    ("P05CA", "Economy Mode Switch Circuit High"),
    ("P05CB", "Vehicle Hardware Incompatibility"),
    ("P05CC", "Cold Start A Camshaft Position Timing Performance Bank 1"),
    ("P05CD", "Cold Start A Camshaft Position Timing Performance Bank 2"),
    ("P05CE", "Cold Start B Camshaft Position Timing Performance Bank 1"),
    ("P05CF", "Cold Start B Camshaft Position Timing Performance Bank 2"),
    ("P05D0", "Driver Mode Select Switch A Circuit"),
    ("P05D1", "Driver Mode Select Switch A Circuit Low"),
    ("P05D2", "Driver Mode Select Switch A Circuit High"),
    ("P05D3", "Driver Mode Select Switch A Range/Performance"),
    ("P05D4", "Driver Mode Select Switch B Circuit"),
    ("P05D5", "Driver Mode Select Switch B Circuit Low"),
    ("P05D6", "Driver Mode Select Switch B Circuit High"),
    ("P05D7", "Driver Mode Select Switch B Range/Performance"),
    ("P05D8", "PCV Regulator Valve Control Circuit/Open"),
    ("P05D9", "PCV Regulator Valve Control Circuit Low"),
    ("P05DA", "PCV Regulator Valve Control Circuit High"),
    ("P05DB", "Brake Pedal Position Sensor B Circuit/Open"),
    ("P05DC", "Brake Pedal Position Sensor B Circuit Range/Performance"),
    ("P05DD", "Brake Pedal Position Sensor B Circuit Low"),
    ("P05DE", "Brake Pedal Position Sensor B Circuit High"),
    ("P05DF", "Brake Pedal Position Sensor B Circuit Intermittent/Erratic"),
    ("P05E0", "Brake Pedal Position Sensor A/B Correlation"),
    ("P05E1", "A/C Refrigerant Pressure Sensor A Circuit Intermittent/Erratic"),
    ("P05E2", "A/C Refrigerant Pressure Sensor B Circuit Intermittent/Erratic"),
    ("P05E3", "Park Brake Sensor/Switch Circuit"),
    ("P05E4", "Park Brake Sensor/Switch Circuit Low"),
    ("P05E5", "Park Brake Sensor/Switch Circuit High"),
    ("P05E6", "Park Brake Sensor/Switch Circuit Range/Performance"),
    ("P05E7", "Park Brake Sensor/Switch Circuit Intermittent/Erratic"),
    ("P05E8", "Engine Oil Bypass Valve Control Circuit/Open"),
    ("P05E9", "Engine Oil Bypass Valve Control Circuit Low"),
    ("P05EA", "Engine Oil Bypass Valve Control Circuit High"),
    ("P05EB", "Cold Start SCR NOx Catalyst Inlet Temperature Too Low"),
    ("P05EC", "Cold Start Injection Timing Performance"),
    ("P05ED", "Reductant Heater Control Module Supply Voltage"),
    ("P05EE", "Reductant Pump Supply Voltage Circuit/Open"),
    ("P05EF", "Reductant Pump Supply Voltage Circuit Low"),
    ("P05F0", "Reductant Pump Supply Voltage Circuit High"),
    ("P05F1", "Reductant Pump Supply Voltage Circuit Stuck On"),
    ("P05F2", "Reductant Pump Supply Voltage Circuit Stuck Off"),
    ("P05F3", "Exhaust Aftertreatment Power Relay Control Circuit/Open"),
    ("P05F4", "Exhaust Aftertreatment Power Relay Control Circuit Low"),
    ("P05F5", "Exhaust Aftertreatment Power Relay Control Circuit High"),
    ("P05F6", "Exhaust Aftertreatment Power Relay Control Circuit Stuck On"),
    ("P05F7", "Exhaust Aftertreatment Power Relay Control Circuit Stuck Off"),
    ("P05F8", "Reductant Heater Control Module Performance"),
    ("P05F9", "Stop-Start Status Signal Circuit"),
    ("P05FA", "Stop-Start Status Signal Circuit Low"),
    ("P05FB", "Stop-Start Status Signal Circuit High"),
    ("P05FC", "Cold Start Fuel Pressure Performance Bank 2"),
    ("P05FD", "Turbocharger/Supercharger Boost Control A Temperature Too High"),
    ("P05FE", "Active Grille Air Shutter C Performance/Stuck Off"),
    ("P05FF", "Brake Pressure Sensor/Brake Pedal Position Sensor Correlation"),
    ("P0600", "Serial communication link malfunction"),
    ("P0601", "Internal control module memory check sum error"),
    ("P0602", "Control Module Programming Error"),
    ("P0603", "Internal control module keep alive memory (KAM) error"),
    ("P0604", "Internal control module random access memory (RAM) error"),
    ("P0605", "Internal Control Module Read Only Memory (ROM) Error"),
    ("P0606", "ECM/PCM processor fault"),
    ("P0607", "Control Module Performance"),
    ("P0608", "Control Module VSS Output A"),
    ("P0609", "Control Module VSS Output B"),
    ("P060A", "Internal Control Module Monitoring Processor Performance"),
    ("P060B", "Internal Control Module A/D Processing Performance"),
    ("P060C", "Internal Control Module Main Processor Performance"),
    ("P060D", "Internal Control Module Accelerator Pedal Position Performance"),
    ("P060E", "Internal Control Module Throttle Position Performance"),
    ("P060F", "Internal Control Module Coolant Temperature Performance"),
    ("P0610", "Control Module Vehicle Options Error"),
    ("P0611", "Fuel Injector Control Module Performance"),
    ("P0612", "Fuel Injector Control Module Relay Control"),
    ("P0613", "TCM Processor"),
    ("P0614", "ECM/TCM Incompatible"),
    ("P0615", "Starter Relay A Circuit"),
    ("P0616", "Starter Relay A Circuit Low"),
    ("P0617", "Starter Relay A Circuit High"),
    ("P0618", "Alternative Fuel Control Module KAM Error"),
    ("P0619", "Alternative Fuel Control Module RAM/ROM Error"),
    ("P061A", "Internal Control Module Torque Performance"),
    ("P061B", "Internal Control Module Torque Calculation Performance"),
    ("P061C", "Internal Control Module Engine RPM Performance"),
    ("P061D", "Internal Control Module Engine Air Mass Performance"),
    ("P061E", "Internal Control Module Brake Signal Performance"),
    ("P061F", "Internal Control Module Throttle Actuator Controller Performance"),
    ("P0620", "Generator control circuit malfunction"),
    ("P0621", "Generator Lamp/L Terminal Circuit"),
    ("P0622", "Generator Field/F Terminal Circuit"),
    ("P0623", "Generator Lamp Control Circuit"),
    ("P0624", "Fuel Cap Lamp Control Circuit"),
    ("P0625", "Generator field terminal circuit low"),
    ("P0626", "Generator Field/F Terminal Circuit High"),
    ("P0627", "Fuel Pump A Control Circuit/Open"),
    ("P0628", "Fuel Pump A Control Circuit Low"),
    ("P0629", "Fuel Pump A Control Circuit High"),
    ("P062A", "Fuel Pump A Control Circuit Range/Performance"),
    ("P062B", "Internal Control Module Fuel Injector Control Performance"),
    ("P062C", "Internal Control Module Vehicle Speed Performance"),
    ("P062D", "Fuel Injector Driver Circuit Performance Bank 1"),
    ("P062E", "Fuel Injector Driver Circuit Performance Bank 2"),
    ("P062F", "Internal Control Module EEPROM Error"),
    ("P0630", "VIN Not Programmed or Incompatible ECM/PCM"),
    ("P0631", "VIN Not Programmed or Incompatible TCM"),
    ("P0632", "Odometer Not Programmed ECM/PCM"),
    ("P0633", "Immobilizer Key Not Programmed ECM/PCM"),
    ("P0634", "Control Module Internal Temperature A Too High"),
    ("P0635", "Power Steering Control Circuit"),
    ("P0636", "Power Steering Control Circuit Low"),
    ("P0637", "Power Steering Control Circuit High"),
    ("P0638", "Throttle Actuator Control Range/Performance Bank 1"),
    ("P0639", "Throttle Actuator Control Range/Performance Bank 2"),
    ("P063A", "Generator Voltage Sense Circuit A"),
    ("P063B", "Generator Voltage Sense Circuit A Range/Performance"),
    ("P063C", "Generator Voltage Sense Circuit A Low"),
    ("P063D", "Generator Voltage Sense Circuit A High"),
    ("P063E", "Auto Configuration Throttle Input Not Present Bank 1"),
    ("P063F", "Auto Configuration Engine Coolant Temperature Input Not Present"),
    ("P0640", "Intake Air Heater Control Circuit"),
    ("P0641", "Sensor Reference Voltage A Circuit/Open"),
    ("P0642", "Sensor Reference Voltage A Circuit Low"),
    ("P0643", "Sensor Reference Voltage A Circuit High"),
    ("P0644", "Driver Display Serial Communication Circuit"),
    ("P0645", "A/C Clutch Relay Control Circuit"),
    ("P0646", "A/C Clutch Relay Control Circuit Low"),
    ("P0647", "A/C Clutch Relay Control Circuit High"),
    ("P0648", "Immobilizer Lamp Control Circuit"),
    ("P0649", "Speed Control Lamp Control Circuit"),
    ("P064A", "Fuel Pump Control Module A"),
    ("P064B", "PTO Control Module"),
    ("P064C", "Glow Plug Control Module 1"),
    ("P064D", "Internal Control Module O2 Sensor Processor Performance Bank 1"),
    ("P064E", "Internal Control Module O2 Sensor Processor Performance Bank 2"),
    ("P064F", "Unauthorized Software/Calibration Detected"),
    ("P0650", "MIL Control Circuit/Open"),
    ("P0651", "Sensor Reference Voltage B Circuit/Open"),
    ("P0652", "Sensor Reference Voltage B Circuit Low"),
    ("P0653", "Sensor Reference Voltage B Circuit High"),
    ("P0654", "Engine RPM Output Circuit/Open"),
    ("P0655", "Engine Hot Lamp Output Control Circuit"),
    ("P0656", "Fuel Level Output Circuit"),
    ("P0657", "Actuator Supply Voltage A Circuit/Open"),
    ("P0658", "Actuator Supply Voltage A Circuit Low"),
    ("P0659", "Actuator Supply Voltage A Circuit High"),
    ("P065A", "Generator System Performance"),
    ("P065B", "Generator A Control Circuit Range/Performance"),
    ("P065C", "Generator A Mechanical Performance"),
    ("P065D", "Reductant System Malfunction Lamp Control Circuit"),
    ("P065E", "Intake Manifold Tuning Valve Performance Bank 1"),
    ("P065F", "Intake Manifold Tuning Valve Performance Bank 2"),
    ("P0660", "Intake Manifold Tuning Valve Control Circuit/Open Bank 1"),
    ("P0661", "Intake Manifold Tuning Valve Control Circuit Low Bank 1"),
    ("P0662", "Intake Manifold Tuning Valve Control Circuit High Bank 1"),
    ("P0663", "Intake Manifold Tuning Valve Control Circuit/Open Bank 2"),
    ("P0664", "Intake Manifold Tuning Valve Control Circuit Low Bank 2"),
    ("P0665", "Intake Manifold Tuning Valve Control Circuit High Bank 2"),
    ("P0666", "Control Module Internal Temperature Sensor A Circuit"),
    ("P0667", "Control Module Internal Temperature Sensor A Range/Performance"),
    ("P0668", "Control Module Internal Temperature Sensor A Circuit Low"),
    ("P0669", "Control Module Internal Temperature Sensor A Circuit High"),
    ("P066A", "Cylinder 1 Glow Plug Control Circuit Low"),
    ("P066B", "Cylinder 1 Glow Plug Control Circuit High"),
    ("P066C", "Cylinder 2 Glow Plug Control Circuit Low"),
    ("P066D", "Cylinder 2 Glow Plug Control Circuit High"),
    ("P066E", "Cylinder 3 Glow Plug Control Circuit Low"),
    ("P066F", "Cylinder 3 Glow Plug Control Circuit High"),
    ("P0670", "Glow Plug Control Module 1 Control Circuit/Open"),
    ("P0671", "Cylinder 1 Glow Plug Circuit/Open"),
    ("P0672", "Cylinder 2 Glow Plug Circuit/Open"),
    ("P0673", "Cylinder 3 Glow Plug Circuit/Open"),
    ("P0674", "Cylinder 4 Glow Plug Circuit/Open"),
    ("P0675", "Cylinder 5 Glow Plug Circuit/Open"),
    ("P0676", "Cylinder 6 Glow Plug Circuit/Open"),
    ("P0677", "Cylinder 7 Glow Plug Circuit/Open"),
    ("P0678", "Cylinder 8 Glow Plug Circuit/Open"),
    ("P0679", "Cylinder 9 Glow Plug Circuit/Open"),
    ("P067A", "Cylinder 4 Glow Plug Control Circuit Low"),
    ("P067B", "Cylinder 4 Glow Plug Control Circuit High"),
    ("P067C", "Cylinder 5 Glow Plug Control Circuit Low"),
    ("P067D", "Cylinder 5 Glow Plug Control Circuit High"),
    ("P067E", "Cylinder 6 Glow Plug Control Circuit Low"),
    ("P067F", "Cylinder 6 Glow Plug Control Circuit High"),
    ("P0680", "Cylinder 10 Glow Plug Circuit/Open"),
    ("P0681", "Cylinder 11 Glow Plug Circuit/Open"),
    ("P0682", "Cylinder 12 Glow Plug Circuit/Open"),
    ("P0683", "Glow Plug Control Module 1 to PCM Communication Circuit"),
    ("P0684", "Glow Plug Control Module 1 to PCM Communication Circuit Range/Performance"),
    ("P0685", "ECM/PCM Power Relay Control Circuit/Open"),
    ("P0686", "ECM/PCM Power Relay Control Circuit Low"),
    ("P0687", "ECM/PCM Power Relay Control Circuit High"),
    ("P0688", "ECM/PCM Power Relay Sense Circuit/Open"),
    ("P0689", "ECM/PCM Power Relay Sense Circuit Low"),
    ("P068A", "ECM/PCM Power Relay De-Energized Performance Too Early"),
    ("P068B", "ECM/PCM Power Relay De-Energized Performance Too Late"),
    ("P068C", "Cylinder 7 Glow Plug Control Circuit Low"),
    ("P068D", "Cylinder 7 Glow Plug Control Circuit High"),
    ("P068E", "Cylinder 8 Glow Plug Control Circuit Low"),
    ("P068F", "Cylinder 8 Glow Plug Control Circuit High"),
    ("P0690", "ECM/PCM Power Relay Sense Circuit High"),
    ("P0691", "Fan 1 Control Circuit Low"),
    ("P0692", "Fan 1 Control Circuit High"),
    ("P0693", "Fan 2 Control Circuit Low"),
    ("P0694", "Fan 2 Control Circuit High"),
    ("P0695", "Fan 3 Control Circuit Low"),
    ("P0696", "Fan 3 Control Circuit High"),
    ("P0697", "Sensor Reference Voltage C Circuit/Open"),
    ("P0698", "Sensor Reference Voltage C Circuit Low"),
    ("P0699", "Sensor Reference Voltage C Circuit High"),
    ("P069A", "Cylinder 9 Glow Plug Control Circuit Low"),
    ("P069B", "Cylinder 9 Glow Plug Control Circuit High"),
    ("P069C", "Cylinder 10 Glow Plug Control Circuit Low"),
    ("P069D", "Cylinder 10 Glow Plug Control Circuit High"),
    ("P069E", "Fuel Pump Control Module Requested MIL Illumination"),
    ("P069F", "Throttle Actuator Control Lamp Control Circuit"),
    ("P06A0", "Variable A/C Compressor Control Circuit"),
    ("P06A1", "Variable A/C Compressor Control Circuit Low"),
    ("P06A2", "Variable A/C Compressor Control Circuit High"),
    ("P06A3", "Sensor Reference Voltage D Circuit/Open"),
    ("P06A4", "Sensor Reference Voltage D Circuit Low"),
    ("P06A5", "Sensor Reference Voltage D Circuit High"),
    ("P06A6", "Sensor Reference Voltage A Circuit Range/Performance"),
    ("P06A7", "Sensor Reference Voltage B Circuit Range/Performance"),
    ("P06A8", "Sensor Reference Voltage C Circuit Range/Performance"),
    ("P06A9", "Sensor Reference Voltage D Circuit Range/Performance"),
    ("P06AA", "Control Module Internal Temperature B Too High"),
    ("P06AB", "Control Module Internal Temperature Sensor B Circuit"),
    ("P06AC", "Control Module Internal Temperature Sensor B Range/Performance"),
    ("P06AD", "Control Module Internal Temperature Sensor B Circuit Low"),
    ("P06AE", "Control Module Internal Temperature Sensor B Circuit High"),
    ("P06AF", "Torque Management System Forced Engine Shutdown"),
    ("P06B0", "Sensor Power Supply A Circuit/Open"),
    ("P06B1", "Sensor Power Supply A Circuit Low"),
    ("P06B2", "Sensor Power Supply A Circuit High"),
    ("P06B3", "Sensor Power Supply B Circuit/Open"),
    ("P06B4", "Sensor Power Supply B Circuit Low"),
    ("P06B5", "Sensor Power Supply B Circuit High"),
    ("P06B6", "Internal Control Module Knock/Combustion Vibration Sensor Processor 1 Performance"),
    ("P06B7", "Internal Control Module Knock/Combustion Vibration Sensor Processor 2 Performance"),
    ("P06B8", "Internal Control Module Non-Volatile Random Access Memory (NVRAM) Error"),
    ("P06B9", "Cylinder 1 Glow Plug Circuit Range/Performance"),
    ("P06BA", "Cylinder 2 Glow Plug Circuit Range/Performance"),
    ("P06BB", "Cylinder 3 Glow Plug Circuit Range/Performance"),
    ("P06BC", "Cylinder 4 Glow Plug Circuit Range/Performance"),
    ("P06BD", "Cylinder 5 Glow Plug Circuit Range/Performance"),
    ("P06BE", "Cylinder 6 Glow Plug Circuit Range/Performance"),
    ("P06BF", "Cylinder 7 Glow Plug Circuit Range/Performance"),
    ("P06C0", "Cylinder 8 Glow Plug Circuit Range/Performance"),
    ("P06C1", "Cylinder 9 Glow Plug Circuit Range/Performance"),
    ("P06C2", "Cylinder 10 Glow Plug Circuit Range/Performance"),
    ("P06C3", "Cylinder 11 Glow Plug Circuit Range/Performance"),
    ("P06C4", "Cylinder 12 Glow Plug Circuit Range/Performance"),
    ("P06C5", "Cylinder 1 Glow Plug Incorrect"),
    ("P06C6", "Cylinder 2 Glow Plug Incorrect"),
    ("P06C7", "Cylinder 3 Glow Plug Incorrect"),
    ("P06C8", "Cylinder 4 Glow Plug Incorrect"),
    ("P06C9", "Cylinder 5 Glow Plug Incorrect"),
    ("P06CA", "Cylinder 6 Glow Plug Incorrect"),
    ("P06CB", "Cylinder 7 Glow Plug Incorrect"),
    ("P06CC", "Cylinder 8 Glow Plug Incorrect"),
    ("P06CD", "Cylinder 9 Glow Plug Incorrect"),
    ("P06CE", "Cylinder 10 Glow Plug Incorrect"),
    ("P06CF", "Cylinder 11 Glow Plug Incorrect"),
    ("P06D0", "Cylinder 12 Glow Plug Incorrect"),
    ("P06D1", "Internal Control Module Ignition Coil Control Performance"),
    ("P06D2", "Sensor Reference Voltage E Circuit/Open"),
    ("P06D3", "Sensor Reference Voltage E Circuit Low"),
    ("P06D4", "Sensor Reference Voltage E Circuit High"),
    ("P06D5", "Sensor Reference Voltage E Circuit Range/Performance"),
    ("P06D6", "Sensor Reference Voltage F Circuit/Open"),
    ("P06D7", "Sensor Reference Voltage F Circuit Low"),
    ("P06D8", "Sensor Reference Voltage F Circuit High"),
    ("P06D9", "Sensor Reference Voltage F Circuit Range/Performance"),
    ("P06DA", "Engine Oil Pressure Control Circuit/Open"),
    ("P06DB", "Engine Oil Pressure Control Circuit Low"),
    ("P06DC", "Engine Oil Pressure Control Circuit High"),
    ("P06DD", "Engine Oil Pressure Control Circuit Performance/Stuck Off"),
    ("P06DE", "Engine Oil Pressure Control Circuit Stuck On"),
    ("P06DF", "Glow Plug Control Module 1 Memory Checksum Error"),
    ("P06E0", "Cylinder 11 Glow Plug Control Circuit Low"),
    ("P06E1", "Cylinder 11 Glow Plug Control Circuit High"),
    ("P06E2", "Cylinder 12 Glow Plug Control Circuit Low"),
    ("P06E3", "Cylinder 12 Glow Plug Control Circuit High"),
    ("P06E4", "Control Module Wake-up Circuit Performance"),
    ("P06E5", "Glow Plug Control Module 1 Performance"),
    ("P06E6", "Sensor Power Supply C Circuit/Open"),
    ("P06E7", "Sensor Power Supply C Circuit Low"),
    ("P06E8", "Sensor Power Supply C Circuit High"),
    ("P06E9", "Engine Starter Performance"),
    ("P06EA", "NOx Sensor Processor Performance Bank 1 Sensor 1"),
    ("P06EB", "NOx Sensor Processor Performance Bank 1 Sensor 2"),
    ("P06EC", "Fuel Injector Control Module Requested MIL Illumination"),
    ("P06ED", "Engine RPM Output Circuit Low"),
    ("P06EE", "Engine RPM Output Circuit High"),
    ("P06EF", "Engine Restart Performance"),
    ("P06F0", "Reductant Control Module Internal Temperature Sensor Circuit"),
    ("P06F1", "Reductant Control Module Internal Temperature Sensor Range/Performance"),
    ("P06F2", "Reductant Control Module Internal Temperature Sensor Circuit Low"),
    ("P06F3", "Reductant Control Module Internal Temperature Sensor Circuit High"),
    ("P06F4", "Stop-Start Mode Lamp Control Circuit"),
    ("P06F5", "Glow Plug Control Module 2"),
    ("P06F6", "Glow Plug Control Module 2 Control Circuit/Open"),
    ("P06F7", "Glow Plug Control Module 2 Control Circuit Low"),
    ("P06F8", "Glow Plug Control Module 2 Control Circuit High"),
    ("P06F9", "Glow Plug Control Module 2 System Voltage"),
    ("P06FA", "Glow Plug Control Module 2 Performance"),
    ("P06FB", "Glow Plug Control Module 2 Memory Checksum Error"),
    ("P06FC", "Glow Plug Control Module 2 to PCM Communication Circuit"),
    ("P06FD", "Glow Plug Control Module 2 to PCM Communication Circuit Range/Performance"),
    ("P06FE", "Cold Start Diesel Intake Air Flow Control Performance"),
    ("P06FF", "Economy Mode Lamp Control Circuit"),
    ("P0700", "Transmission control system malfunction (MIL request)"),
    ("P0705", "Transmission range sensor circuit malfunction"),
    ("P0706", "Transmission Range Sensor A Circuit Range/Performance"),
    ("P0707", "Transmission Range Sensor A Circuit Low"),
    ("P0710", "Transmission Fluid Temperature Sensor A Circuit"),
    ("P0711", "Transmission Fluid Temperature Sensor A Circuit Range/Performance"),
    ("P0712", "Transmission Fluid Temperature Sensor A Circuit Low"),
    ("P0713", "Transmission Fluid Temperature Sensor A Circuit High"),
    ("P0715", "Input/turbine speed sensor A circuit malfunction"),
    ("P0717", "Input/Turbine Shaft Speed Sensor A Circuit No Signal"),
    ("P0720", "Output speed sensor circuit malfunction"),
    ("P0722", "Output Shaft Speed Sensor Circuit No Signal"),
    ("P0730", "Incorrect Gear Ratio"),
    ("P0740", "Torque converter clutch circuit malfunction"),
    ("P0741", "Torque converter clutch circuit performance or stuck off"),
    ("P0742", "Torque Converter Clutch Circuit Stuck On"),
    ("P0750", "Shift solenoid A malfunction"),
    ("P0751", "Shift Solenoid A Performance/Stuck Off"),
    ("P0752", "Shift Solenoid A Stuck On"),
    ("P0755", "Shift solenoid B malfunction"),
    ("P0760", "Shift solenoid C malfunction"),
    ("P0780", "Shift Error"),
    ("P0A80", "Replace hybrid battery pack"),
    ("U0001", "High speed CAN communication bus"),
    ("U0073", "Control module communication bus A off"),
    ("U0100", "Lost communication with ECM/PCM A"),
    ("U0101", "Lost communication with transmission control module"),
    ("U0121", "Lost communication with anti-lock brake system (ABS) control module"),
    ("U0155", "Lost communication with instrument panel cluster (IPC) control module"),
    ("U0401", "Invalid data received from ECM/PCM A"),
];

/// Human-readable description for a 5-character DTC, if known offline.
pub fn describe(code: &str) -> Option<&'static str> {
    let upper = code.to_ascii_uppercase();
    DTC_DESCRIPTIONS
        .iter()
        .find(|(c, _)| *c == upper)
        .map(|(_, d)| *d)
}

/// Description or a generic category fallback for unknown codes.
pub fn describe_or_generic(code: &str) -> &'static str {
    if let Some(d) = describe(code) {
        return d;
    }
    match code.as_bytes().first().map(|b| b.to_ascii_uppercase()) {
        Some(b'P') => "Powertrain code (manufacturer-specific or not in offline table)",
        Some(b'C') => "Chassis code (manufacturer-specific or not in offline table)",
        Some(b'B') => "Body code (manufacturer-specific or not in offline table)",
        Some(b'U') => "Network/communication code (manufacturer-specific or not in offline table)",
        _ => "Unknown DTC",
    }
}

/// Description for a UDS Failure Type Byte (FTB), for common SAE J2012 values.
pub fn failure_type_name(ftb: u8) -> &'static str {
    match ftb {
        0x00 => "No sub-type information",
        0x11 => "Circuit short to ground",
        0x12 => "Circuit short to power",
        0x13 => "Circuit open",
        0x14 => "Circuit short to ground or open",
        0x15 => "Circuit short to battery or open",
        0x16 => "Circuit voltage below threshold",
        0x17 => "Circuit voltage above threshold",
        0x1F => "Circuit intermittent",
        0x2F => "Signal invalid / general failure",
        _ => "Failure type",
    }
}

/// Türkçe DTC açıklamaları — `DTC_DESCRIPTIONS` ile birebir aynı kod seti
/// (test ile doğrulanır).
const DTC_TR_DESCRIPTIONS: &[(&str, &str)] = &[
    ("B1000", "Elektronik kontrol ünitesi arızası"),
    ("C0035", "Sol ön tekerlek hız sensörü devre arızası"),
    ("C0040", "Sağ ön tekerlek hız sensörü devre arızası"),
    ("C0110", "Pompa motoru devre arızası"),
    ("C1200", "Sol ön tekerlek hız sensörü arızası"),
    ("C1234", "Tekerlek hız sensörü giriş sinyali eksik"),
    ("P0001", "Yakıt Miktar Regülatörü A Kontrol Devresi/Açık Devre"),
    ("P0002", "Yakıt Miktar Regülatörü A Kontrol Devresi Aralık/Performans"),
    ("P0003", "Yakıt Miktar Regülatörü A Kontrol Devresi Düşük"),
    ("P0004", "Yakıt Miktar Regülatörü A Kontrol Devresi Yüksek"),
    ("P0005", "Yakıt Kapatma Valfi A Kontrol Devresi/Açık Devre"),
    ("P0006", "Yakıt Kapatma Valfi A Kontrol Devresi Düşük"),
    ("P0007", "Yakıt Kapatma Valfi A Kontrol Devresi Yüksek"),
    ("P0008", "Motor Konum Sistemi Performansı Bank 1"),
    ("P0009", "Motor Konum Sistemi Performansı Bank 2"),
    ("P000A", "A Eksantrik Mili Konumu Yavaş Tepki Bank 1"),
    ("P000B", "B Eksantrik Mili Konumu Yavaş Tepki Bank 1"),
    ("P000E", "Yakıt Miktar Regülatörü Kontrolü Öğrenme Sınırı Aşıldı"),
    ("P000F", "Yakıt Sistemi Aşırı Basınç Tahliye Valfi Devreye Girdi"),
    ("P0010", "\"A\" Eksantrik Mili Konum Aktüatör Devresi (Bank 1)"),
    ("P0011", "Emme eksantrik mili zamanlaması aşırı ileride veya sistem performansı (bank 1)"),
    ("P0012", "\"A\" Eksantrik Mili Konumu - Zamanlama Aşırı Gecikmeli (Bank 1)"),
    ("P0013", "\"B\" Eksantrik Mili Konum Aktüatör Devresi (Bank 1)"),
    ("P0014", "\"B\" Eksantrik Mili Konumu - Zamanlama Aşırı İleri veya Sistem Performansı (Bank 1)"),
    ("P0015", "\"B\" Eksantrik Mili Konumu - Zamanlama Aşırı Gecikmeli (Bank 1)"),
    ("P0016", "Krank mili/eksantrik mili konum uyumsuzluğu (bank 1 sensör A)"),
    ("P0017", "Krank Mili Konumu - Eksantrik Mili Konumu Uyumsuzluğu (Bank 1 Sensör B)"),
    ("P0018", "Krank Mili Konumu - Eksantrik Mili Konumu Uyumsuzluğu (Bank 2 Sensör A)"),
    ("P0019", "Krank Mili Konumu - Eksantrik Mili Konumu Uyumsuzluğu (Bank 2 Sensör B)"),
    ("P0020", "\"A\" Eksantrik Mili Konum Aktüatör Devresi (Bank 2)"),
    ("P0021", "\"A\" Eksantrik Mili Konumu - Zamanlama Aşırı İleri veya Sistem Performansı (Bank 2)"),
    ("P0022", "\"A\" Eksantrik Mili Konumu - Zamanlama Aşırı Gecikmeli (Bank 2)"),
    ("P0024", "\"B\" Eksantrik Mili Konumu - Zamanlama Aşırı İleri veya Sistem Performansı (Bank 2)"),
    ("P0026", "Emme Valfi Kontrol Solenoidi Devresi Aralık/Performans (Bank 1)"),
    ("P0027", "Egzoz Valfi Kontrol Solenoidi Devresi Aralık/Performans (Bank 1)"),
    ("P0028", "Emme Valfi Kontrol Solenoidi Devresi Aralık/Performans (Bank 2)"),
    ("P0029", "Egzoz Valfi Kontrol Solenoidi Devresi Aralık/Performans (Bank 2)"),
    ("P0030", "Isıtmalı oksijen sensörü ısıtıcı kontrol devresi (bank 1 sensör 1)"),
    ("P0031", "HO2S Isıtıcı Kontrol Devresi Düşük (Bank 1 Sensör 1)"),
    ("P0032", "HO2S Isıtıcı Kontrol Devresi Yüksek (Bank 1 Sensör 1)"),
    ("P0033", "Turbo Bypass Valfi A Kontrol Devresi"),
    ("P0034", "Turbo/Süperşarj Bypass Valfi A Kontrol Devresi Düşük"),
    ("P0035", "Turbo Bypass Valfi A Kontrol Devresi Yüksek"),
    ("P0036", "HO2S Isıtıcı Kontrol Devresi (Bank 1 Sensör 2)"),
    ("P0037", "HO2S Isıtıcı Kontrol Devresi Düşük (Bank 1 Sensör 2)"),
    ("P0038", "HO2S Isıtıcı Kontrol Devresi Yüksek (Bank 1 Sensör 2)"),
    ("P0039", "Turbo/Süperşarj Bypass Valfi A Kontrol Devresi Aralık/Performans"),
    ("P003A", "Turbo/Süperşarj Basınç Kontrolü A Konumu Öğrenme Sınırı Aşıldı"),
    ("P003B", "Turbo/Süperşarj Basınç Kontrolü B Konumu Öğrenme Sınırı Aşıldı"),
    ("P0040", "O2 Sensör Sinyalleri Ters Bağlanmış Bank 1 Sensör 1/Bank 2 Sensör 1"),
    ("P0041", "O2 Sensör Sinyalleri Ters Bağlanmış Bank 1 Sensör 2/Bank 2 Sensör 2"),
    ("P0042", "HO2S Isıtıcı Kontrol Devresi (Bank 1 Sensör 3)"),
    ("P0043", "HO2S Isıtıcı Kontrol Devresi Düşük (Bank 1 Sensör 3)"),
    ("P0044", "HO2S Isıtıcı Kontrol Devresi Yüksek (Bank 1 Sensör 3)"),
    ("P0045", "Turbo/Süperşarj Basınç Kontrolü A Devresi/Açık Devre"),
    ("P0046", "Turbo/Süperşarj Basınç Kontrolü A Devresi Aralık/Performans"),
    ("P0047", "Turbo/Süperşarj Basınç Kontrolü A Devresi Düşük"),
    ("P0048", "Turbo/Süperşarj Basınç Kontrolü A Devresi Yüksek"),
    ("P0049", "Turbo/Süperşarj A Türbini Aşırı Hız"),
    ("P0050", "HO2S Isıtıcı Kontrol Devresi (Bank 2 Sensör 1)"),
    ("P0051", "HO2S Isıtıcı Kontrol Devresi Düşük (Bank 2 Sensör 1)"),
    ("P0052", "HO2S Isıtıcı Kontrol Devresi Yüksek (Bank 2 Sensör 1)"),
    ("P0053", "HO2S Isıtıcı Direnci Bank 1 Sensör 1"),
    ("P0065", "Hava Destekli Enjektör Kontrolü Aralık/Performans"),
    ("P0066", "Hava Destekli Enjektör Kontrol Devresi Düşük"),
    ("P0067", "Hava Destekli Enjektör Kontrol Devresi Yüksek"),
    ("P0068", "MAP/MAF - Gaz Kelebeği Konum Uyumsuzluğu"),
    ("P0069", "Emme Manifoldu Mutlak Basıncı - Barometrik Basınç Uyumsuzluğu"),
    ("P006A", "MAP - Kütlesel/Hacimsel Hava Akışı Uyumsuzluğu Bank 1"),
    ("P006B", "MAP - Egzoz Basıncı Uyumsuzluğu"),
    ("P006C", "MAP - Turbo/Süperşarj Giriş Basıncı Uyumsuzluğu"),
    ("P0070", "Dış Hava Sıcaklık Sensörü Devresi A"),
    ("P0071", "Dış Hava Sıcaklık Sensörü Devresi A Aralık/Performans"),
    ("P0072", "Dış Hava Sıcaklık Sensörü Devresi A Düşük"),
    ("P0073", "Dış Hava Sıcaklık Sensörü Devresi A Yüksek"),
    ("P0074", "Dış Hava Sıcaklık Sensörü Devresi A Aralıklı/Düzensiz"),
    ("P0075", "Emme Valfi Kontrol Solenoidi Devresi Bank 1"),
    ("P0076", "Emme Valfi Kontrol Solenoidi Devresi Düşük Bank 1"),
    ("P0077", "Emme Valfi Kontrol Solenoidi Devresi Yüksek Bank 1"),
    ("P007B", "Şarj Havası Soğutucusu Sıcaklık Sensörü Devresi Aralık/Performans Bank 1"),
    ("P007C", "Şarj Havası Soğutucusu Sıcaklık Sensörü Devresi Düşük Bank 1"),
    ("P007D", "Şarj Havası Soğutucusu Sıcaklık Sensörü Devresi Yüksek Bank 1"),
    ("P0087", "Yakıt Rayı/Sistem Basıncı - Çok Düşük"),
    ("P0088", "Yakıt Rayı/Sistem Basıncı - Çok Yüksek"),
    ("P0089", "Yakıt Basınç Regülatörü A Performansı"),
    ("P008A", "Alçak Basınçlı Yakıt Sistemi Basıncı - Çok Düşük"),
    ("P008B", "Alçak Basınçlı Yakıt Sistemi Basıncı - Çok Yüksek"),
    ("P0090", "Yakıt Basınç Regülatörü A Kontrol Devresi/Açık Devre"),
    ("P0091", "Yakıt Basınç Regülatörü A Kontrol Devresi Düşük"),
    ("P0092", "Yakıt Basınç Regülatörü A Kontrol Devresi Yüksek"),
    ("P0093", "Yakıt Sistemi Kaçağı Algılandı - Büyük Kaçak"),
    ("P0094", "Yakıt Sistemi Kaçağı Algılandı - Küçük Kaçak"),
    ("P0100", "Hava akış ölçer devresi arızası"),
    ("P0101", "Hava akış ölçer devresi aralık/performans sorunu"),
    ("P0102", "Hava akış ölçer devresi düşük giriş"),
    ("P0103", "Hava akış ölçer devresi yüksek giriş"),
    ("P0104", "Hava Akış Sensörü A Devresi Aralıklı"),
    ("P0105", "MAP/Barometrik Basınç Sensör Devresi"),
    ("P0106", "Emme manifoldu mutlak basıncı/barometrik basınç devresi aralık/performans sorunu"),
    ("P0107", "Emme manifoldu mutlak basıncı/barometrik basınç devresi düşük giriş"),
    ("P0108", "Emme manifoldu mutlak basıncı/barometrik basınç devresi yüksek giriş"),
    ("P0109", "MAP/Barometrik Basınç Sensör Devresi Aralıklı"),
    ("P0110", "Emme havası sıcaklık sensörü devresi arızası"),
    ("P0111", "Emme Havası Sıcaklık Sensörü 1 Devresi Aralık/Performans Bank 1"),
    ("P0112", "Emme havası sıcaklık sensörü devresi düşük giriş"),
    ("P0113", "Emme havası sıcaklık sensörü devresi yüksek giriş"),
    ("P0115", "Motor soğutma suyu sıcaklık sensörü devresi arızası"),
    ("P0116", "Motor soğutma suyu sıcaklık sensörü devresi aralık/performans sorunu"),
    ("P0117", "Motor soğutma suyu sıcaklık sensörü devresi düşük giriş"),
    ("P0118", "Motor soğutma suyu sıcaklık sensörü devresi yüksek giriş"),
    ("P0120", "Gaz kelebeği/pedal konum sensörü A devresi arızası"),
    ("P0121", "Gaz kelebeği/pedal konum sensörü A devresi aralık/performans sorunu"),
    ("P0122", "Gaz kelebeği/pedal konum sensörü A devresi düşük giriş"),
    ("P0123", "Gaz kelebeği/pedal konum sensörü A devresi yüksek giriş"),
    ("P0125", "Kapalı devre yakıt kontrolü için soğutma suyu sıcaklığı yetersiz"),
    ("P0128", "Termostat (soğutma suyu sıcaklığı düzenleme sıcaklığının altında)"),
    ("P0130", "Oksijen sensörü devresi arızası (bank 1 sensör 1)"),
    ("P0131", "Oksijen sensörü devresi düşük voltaj (bank 1 sensör 1)"),
    ("P0132", "Oksijen sensörü devresi yüksek voltaj (bank 1 sensör 1)"),
    ("P0133", "Oksijen sensörü devresi yavaş tepki (bank 1 sensör 1)"),
    ("P0134", "Oksijen sensörü devresinde aktivite algılanmadı (bank 1 sensör 1)"),
    ("P0135", "Oksijen sensörü ısıtıcı devresi arızası (bank 1 sensör 1)"),
    ("P0136", "Oksijen sensörü devresi arızası (bank 1 sensör 2)"),
    ("P0140", "O2 Sensör Devresi Aktivite Algılanmadı Bank 1 Sensör 2"),
    ("P0141", "Oksijen sensörü ısıtıcı devresi arızası (bank 1 sensör 2)"),
    ("P0142", "O2 Sensör Devresi Bank 1 Sensör 3"),
    ("P0143", "O2 Sensör Devresi Düşük Gerilim Bank 1 Sensör 3"),
    ("P0144", "O2 Sensör Devresi Yüksek Gerilim Bank 1 Sensör 3"),
    ("P0147", "O2 Sensör Isıtıcı Devresi Bank 1 Sensör 3"),
    ("P0148", "Yakıt İletim Hatası"),
    ("P0149", "Yakıt Zamanlama Hatası"),
    ("P0150", "O2 Sensör Devresi Bank 2 Sensör 1"),
    ("P0151", "O2 Sensör Devresi Düşük Gerilim Bank 2 Sensör 1"),
    ("P0152", "O2 Sensör Devresi Yüksek Gerilim Bank 2 Sensör 1"),
    ("P0154", "O2 Sensör Devresi Aktivite Algılanmadı Bank 2 Sensör 1"),
    ("P0155", "O2 Sensör Isıtıcı Devresi Bank 2 Sensör 1"),
    ("P0156", "O2 Sensör Devresi Bank 2 Sensör 2"),
    ("P0157", "O2 Sensör Devresi Düşük Gerilim Bank 2 Sensör 2"),
    ("P0158", "O2 Sensör Devresi Yüksek Gerilim Bank 2 Sensör 2"),
    ("P0160", "O2 Sensör Devresi Aktivite Algılanmadı Bank 2 Sensör 2"),
    ("P0161", "O2 Sensör Isıtıcı Devresi Bank 2 Sensör 2"),
    ("P0162", "O2 Sensör Devresi Bank 2 Sensör 3"),
    ("P0163", "O2 Sensör Devresi Düşük Gerilim Bank 2 Sensör 3"),
    ("P0164", "O2 Sensör Devresi Yüksek Gerilim Bank 2 Sensör 3"),
    ("P0168", "Yakıt Sıcaklığı Çok Yüksek"),
    ("P0169", "Yanlış Yakıt Bileşimi"),
    ("P0170", "Yakıt Trim Bank 1"),
    ("P0171", "Sistem çok fakir (bank 1)"),
    ("P0172", "Sistem çok zengin (bank 1)"),
    ("P0173", "Yakıt Trim Bank 2"),
    ("P0174", "Sistem çok fakir (bank 2)"),
    ("P0175", "Sistem çok zengin (bank 2)"),
    ("P0176", "Yakıt Bileşimi Sensörü Devresi"),
    ("P0177", "Yakıt Bileşimi Sensörü Devresi Aralık/Performans"),
    ("P0178", "Yakıt Bileşimi Sensörü Devresi Düşük"),
    ("P0179", "Yakıt Bileşimi Sensörü Devresi Yüksek"),
    ("P017A", "Silindir Kapağı Sıcaklık Sensörü A Devresi"),
    ("P017B", "Silindir Kapağı Sıcaklık Sensörü A Aralık/Performans"),
    ("P017C", "Silindir Kapağı Sıcaklık Sensörü A Devresi Düşük"),
    ("P017D", "Silindir Kapağı Sıcaklık Sensörü A Devresi Yüksek"),
    ("P0180", "Yakıt Sıcaklık Sensörü A Devresi"),
    ("P0181", "Yakıt Sıcaklık Sensörü A Devresi Aralık/Performans"),
    ("P0182", "Yakıt Sıcaklık Sensörü A Devresi Düşük"),
    ("P0183", "Yakıt Sıcaklık Sensörü A Devresi Yüksek"),
    ("P0185", "Yakıt Sıcaklık Sensörü B Devresi"),
    ("P0186", "Yakıt Sıcaklık Sensörü B Devresi Aralık/Performans"),
    ("P0187", "Yakıt Sıcaklık Sensörü B Devresi Düşük"),
    ("P0188", "Yakıt Sıcaklık Sensörü B Devresi Yüksek"),
    ("P0190", "Yakıt Rayı Basınç Sensörü A Devresi"),
    ("P0191", "Yakıt Rayı Basınç Sensörü A Devresi Aralık/Performans"),
    ("P0192", "Yakıt Rayı Basınç Sensörü A Devresi Düşük"),
    ("P0193", "Yakıt Rayı Basınç Sensörü A Devresi Yüksek"),
    ("P0195", "Motor Yağ Sıcaklık Sensörü A Devresi"),
    ("P0196", "Motor Yağ Sıcaklık Sensörü A Aralık/Performans"),
    ("P0197", "Motor Yağ Sıcaklık Sensörü A Devresi Düşük"),
    ("P0198", "Motor Yağ Sıcaklık Sensörü A Devresi Yüksek"),
    ("P0200", "Enjektör devresi arızası"),
    ("P0201", "Enjektör devresi/açık devre - silindir 1"),
    ("P0202", "Enjektör devresi/açık devre - silindir 2"),
    ("P0203", "Enjektör devresi/açık devre - silindir 3"),
    ("P0204", "Enjektör devresi/açık devre - silindir 4"),
    ("P0205", "Silindir 5 Enjektör A Devresi/Açık Devre"),
    ("P0206", "Silindir 6 Enjektör A Devresi/Açık Devre"),
    ("P0207", "Silindir 7 Enjektör A Devresi/Açık Devre"),
    ("P0208", "Silindir 8 Enjektör A Devresi/Açık Devre"),
    ("P0209", "Silindir 9 Enjektör A Devresi/Açık Devre"),
    ("P020A", "Silindir 1 Enjeksiyon Zamanlaması"),
    ("P020B", "Silindir 2 Enjeksiyon Zamanlaması"),
    ("P020C", "Silindir 3 Enjeksiyon Zamanlaması"),
    ("P020D", "Silindir 4 Enjeksiyon Zamanlaması"),
    ("P020E", "Silindir 5 Enjeksiyon Zamanlaması"),
    ("P020F", "Silindir 6 Enjeksiyon Zamanlaması"),
    ("P0210", "Silindir 10 Enjektör A Devresi/Açık Devre"),
    ("P0211", "Silindir 11 Enjektör A Devresi/Açık Devre"),
    ("P0212", "Silindir 12 Enjektör A Devresi/Açık Devre"),
    ("P0213", "Soğuk Başlatma Enjektörü 1"),
    ("P0214", "Soğuk Başlatma Enjektörü 2"),
    ("P0215", "Motor Durdurma Solenoidi"),
    ("P0216", "Enjektör/Enjeksiyon Zamanlama Kontrol Devresi"),
    ("P0217", "Motor Soğutma Suyu Aşırı Sıcaklık Durumu"),
    ("P0218", "Şanzıman Yağ Sıcaklık Sensörü A Aşırı Sıcaklık Durumu"),
    ("P0219", "Motor Aşırı Hız Durumu"),
    ("P0220", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri B Devresi"),
    ("P0221", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri B Devresi Aralık/Performans"),
    ("P0222", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri B Devresi Düşük"),
    ("P0223", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri B Devresi Yüksek"),
    ("P0224", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri B Devresi Aralıklı"),
    ("P0225", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri C Devresi"),
    ("P0226", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri C Devresi Aralık/Performans"),
    ("P0227", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri C Devresi Düşük"),
    ("P0228", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri C Devresi Yüksek"),
    ("P0229", "Gaz Kelebeği/Pedal Konum Sensörü/Şalteri C Devresi Aralıklı"),
    ("P0230", "Yakıt pompası primer devresi arızası"),
    ("P0231", "Yakıt Pompası İkincil Devresi Düşük"),
    ("P0232", "Yakıt Pompası İkincil Devresi Yüksek"),
    ("P0233", "Yakıt Pompası İkincil Devresi Aralıklı"),
    ("P0234", "Turbo aşırı basınç durumu"),
    ("P0235", "Turbo/Süperşarj Basınç Sensörü A Devresi"),
    ("P0236", "Turbo/Süperşarj Basınç Sensörü A Devresi Aralık/Performans"),
    ("P0237", "Turbo/Süperşarj Basınç Sensörü A Devresi Düşük"),
    ("P0238", "Turbo/Süperşarj Basınç Sensörü A Devresi Yüksek"),
    ("P023F", "Yakıt Pompası İkincil Devresi/Açık Devre"),
    ("P0240", "Turbo/Süperşarj Basınç Sensörü B Devresi Aralık/Performans"),
    ("P0241", "Turbo/Süperşarj Basınç Sensörü B Devresi Düşük"),
    ("P0242", "Turbo/Süperşarj Basınç Sensörü B Devresi Yüksek"),
    ("P0243", "Turbo wastegate solenoid A"),
    ("P0244", "Turbo/Süperşarj Wastegate Aktüatörü A Aralık/Performans"),
    ("P0245", "Turbo/Süperşarj Wastegate Aktüatörü A Düşük"),
    ("P0246", "Turbo/Süperşarj Wastegate Aktüatörü A Yüksek"),
    ("P0247", "Turbo/Süperşarj Wastegate Aktüatörü B"),
    ("P0248", "Turbo/Süperşarj Wastegate Aktüatörü B Aralık/Performans"),
    ("P0249", "Turbo/Süperşarj Wastegate Aktüatörü B Düşük"),
    ("P024A", "Şarj Havası Soğutucusu Baypas Kontrolü A Aralık/Performans"),
    ("P024B", "Şarj Havası Soğutucusu Baypas Kontrolü A Takılı Kaldı"),
    ("P024C", "Şarj Havası Soğutucusu Baypas Konum Sensörü A Devresi"),
    ("P024D", "Şarj Havası Soğutucusu Baypas Konum Sensörü A Devresi Aralık/Performans"),
    ("P024E", "Şarj Havası Soğutucusu Baypas Konum Sensörü A Devresi Düşük"),
    ("P024F", "Şarj Havası Soğutucusu Baypas Konum Sensörü A Devresi Yüksek"),
    ("P0250", "Turbo/Süperşarj Wastegate Aktüatörü B Yüksek"),
    ("P0251", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü A (Kam/Rotor/Enjektör)"),
    ("P0252", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü A Aralık/Performans (Kam/Rotor/Enjektör)"),
    ("P0253", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü A Düşük (Kam/Rotor/Enjektör)"),
    ("P0254", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü A Yüksek (Kam/Rotor/Enjektör)"),
    ("P0255", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü A Aralıklı (Kam/Rotor/Enjektör)"),
    ("P0256", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü B (Kam/Rotor/Enjektör)"),
    ("P0257", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü B Aralık/Performans (Kam/Rotor/Enjektör)"),
    ("P0258", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü B Düşük (Kam/Rotor/Enjektör)"),
    ("P0259", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü B Yüksek (Kam/Rotor/Enjektör)"),
    ("P025A", "Yakıt Pompası Modülü A Kontrol Devresi/Açık Devre"),
    ("P025B", "Yakıt Pompası Modülü A Kontrol Devresi Aralık/Performans"),
    ("P025C", "Yakıt Pompası Modülü A Kontrol Devresi Düşük"),
    ("P025D", "Yakıt Pompası Modülü A Kontrol Devresi Yüksek"),
    ("P025E", "Turbo/Süperşarj Basınç Sensörü A Aralıklı/Düzensiz"),
    ("P025F", "Turbo/Süperşarj Basınç Sensörü B Aralıklı/Düzensiz"),
    ("P0260", "Enjeksiyon Pompası Yakıt Ölçüm Kontrolü B Aralıklı (Kam/Rotor/Enjektör)"),
    ("P0261", "Silindir 1 Enjektör A Devresi Düşük"),
    ("P0262", "Silindir 1 Enjektör A Devresi Yüksek"),
    ("P0263", "Silindir 1 Katkı/Denge"),
    ("P0264", "Silindir 2 Enjektör A Devresi Düşük"),
    ("P0265", "Silindir 2 Enjektör A Devresi Yüksek"),
    ("P0266", "Silindir 2 Katkı/Denge"),
    ("P0267", "Silindir 3 Enjektör A Devresi Düşük"),
    ("P0268", "Silindir 3 Enjektör A Devresi Yüksek"),
    ("P0269", "Silindir 3 Katkı/Denge"),
    ("P026A", "Şarj Havası Soğutucusu Verimi Eşik Değerin Altında"),
    ("P026B", "Enjeksiyon Zamanlaması Performansı"),
    ("P026C", "Yakıt Enjeksiyon Miktarı A Beklenenden Düşük"),
    ("P026D", "Yakıt Enjeksiyon Miktarı A Beklenenden Yüksek"),
    ("P026E", "Şarj Havası Soğutucusu Soğutma Sıvısı Pompası A Performansı"),
    ("P026F", "Soğutma Sıvısı Termostatı Performansı"),
    ("P0270", "Silindir 4 Enjektör A Devresi Düşük"),
    ("P0271", "Silindir 4 Enjektör A Devresi Yüksek"),
    ("P0272", "Silindir 4 Katkı/Denge"),
    ("P0273", "Silindir 5 Enjektör A Devresi Düşük"),
    ("P0274", "Silindir 5 Enjektör A Devresi Yüksek"),
    ("P0275", "Silindir 5 Katkı/Denge"),
    ("P0276", "Silindir 6 Enjektör A Devresi Düşük"),
    ("P0277", "Silindir 6 Enjektör A Devresi Yüksek"),
    ("P0278", "Silindir 6 Katkı/Denge"),
    ("P0279", "Silindir 7 Enjektör A Devresi Düşük"),
    ("P027A", "Yakıt Pompası Modülü B Kontrol Devresi/Açık Devre"),
    ("P027B", "Yakıt Pompası Modülü B Kontrol Devresi Aralık/Performans"),
    ("P027C", "Yakıt Pompası Modülü B Kontrol Devresi Düşük"),
    ("P027D", "Yakıt Pompası Modülü B Kontrol Devresi Yüksek"),
    ("P027E", "Soğuk Başlatma Yakıt Enjeksiyon Miktarı A Beklenenden Düşük"),
    ("P027F", "Soğuk Başlatma Yakıt Enjeksiyon Miktarı A Beklenenden Yüksek"),
    ("P0280", "Silindir 7 Enjektör A Devresi Yüksek"),
    ("P0281", "Silindir 7 Katkı/Denge"),
    ("P0282", "Silindir 8 Enjektör A Devresi Düşük"),
    ("P0283", "Silindir 8 Enjektör A Devresi Yüksek"),
    ("P0284", "Silindir 8 Katkı/Denge"),
    ("P0285", "Silindir 9 Enjektör A Devresi Düşük"),
    ("P0286", "Silindir 9 Enjektör A Devresi Yüksek"),
    ("P0287", "Silindir 9 Katkı/Denge"),
    ("P0288", "Silindir 10 Enjektör A Devresi Düşük"),
    ("P0289", "Silindir 10 Enjektör A Devresi Yüksek"),
    ("P028A", "Şarj Havası Soğutucusu Soğutma Fanı Kontrol Devresi/Açık Devre"),
    ("P028B", "Şarj Havası Soğutucusu Soğutma Fanı Performansı/Kapalı Takılı Kaldı"),
    ("P028C", "Şarj Havası Soğutucusu Soğutma Fanı Açık Takılı Kaldı"),
    ("P028D", "Şarj Havası Soğutucusu Soğutma Fanı Kontrol Devresi Düşük"),
    ("P028E", "Şarj Havası Soğutucusu Soğutma Fanı Kontrol Devresi Yüksek"),
    ("P028F", "Şarj Havası Soğutucusu Soğutma Fanı Kontrol Devresi Sürücüsü Performansı"),
    ("P0290", "Silindir 10 Katkı/Denge"),
    ("P0291", "Silindir 11 Enjektör A Devresi Düşük"),
    ("P0292", "Silindir 11 Enjektör A Devresi Yüksek"),
    ("P0293", "Silindir 11 Katkı/Denge"),
    ("P0294", "Silindir 12 Enjektör A Devresi Düşük"),
    ("P0295", "Silindir 12 Enjektör A Devresi Yüksek"),
    ("P0296", "Silindir 12 Katkı/Denge"),
    ("P0297", "Araç Aşırı Hız Durumu"),
    ("P0298", "Motor Yağı Aşırı Sıcaklık"),
    ("P0299", "Turbo düşük basınç durumu"),
    ("P029A", "Silindir 1 - Yakıt Trim Üst Limitte"),
    ("P029B", "Silindir 1 - Yakıt Trim Alt Limitte"),
    ("P029C", "Silindir 1 - Enjektör Kısıtlı"),
    ("P029D", "Silindir 1 - Enjektör Sızıntısı"),
    ("P029E", "Silindir 2 - Yakıt Trim Üst Limitte"),
    ("P029F", "Silindir 2 - Yakıt Trim Alt Limitte"),
    ("P0300", "Rastgele/çoklu silindir ateşleme hatası algılandı"),
    ("P0301", "Silindir 1 ateşleme hatası algılandı"),
    ("P0302", "Silindir 2 ateşleme hatası algılandı"),
    ("P0303", "Silindir 3 ateşleme hatası algılandı"),
    ("P0304", "Silindir 4 ateşleme hatası algılandı"),
    ("P0305", "Silindir 5 ateşleme hatası algılandı"),
    ("P0306", "Silindir 6 ateşleme hatası algılandı"),
    ("P0307", "Silindir 7 ateşleme hatası algılandı"),
    ("P0308", "Silindir 8 ateşleme hatası algılandı"),
    ("P0309", "Silindir 9 Ateşleme Hatası Algılandı"),
    ("P030A", "Ateşleme A Kontrol Sinyali Devresi/Açık Devre"),
    ("P030B", "Ateşleme A Kontrol Sinyali Devresi Düşük"),
    ("P030C", "Ateşleme A Kontrol Sinyali Devresi Yüksek"),
    ("P030D", "Ateşleme B Kontrol Sinyali Devresi/Açık Devre"),
    ("P030E", "Ateşleme B Kontrol Sinyali Devresi Düşük"),
    ("P030F", "Ateşleme B Kontrol Sinyali Devresi Yüksek"),
    ("P0310", "Silindir 10 Ateşleme Hatası Algılandı"),
    ("P0311", "Silindir 11 Ateşleme Hatası Algılandı"),
    ("P0312", "Silindir 12 Ateşleme Hatası Algılandı"),
    ("P0313", "Düşük Yakıtla Ateşleme Hatası Algılandı"),
    ("P0314", "Tek Silindir Ateşleme Hatası (Silindir Belirtilmedi)"),
    ("P0315", "Krank Mili Konum Sistemi Sapması Öğrenilmedi"),
    ("P0316", "Kalkışta Motor Ateşleme Hatası Algılandı (İlk 1000 Devir)"),
    ("P0317", "Zorlu Yol Donanımı Mevcut Değil"),
    ("P0318", "Zorlu Yol Sensörü A Sinyal Devresi"),
    ("P0319", "Zorlu Yol Sensörü B Sinyal Devresi"),
    ("P031A", "Ateşleme C Kontrol Sinyali Devresi/Açık Devre"),
    ("P031B", "Ateşleme C Kontrol Sinyali Devresi Düşük"),
    ("P031C", "Ateşleme C Kontrol Sinyali Devresi Yüksek"),
    ("P031D", "Ateşleme D Kontrol Sinyali Devresi/Açık Devre"),
    ("P031E", "Ateşleme D Kontrol Sinyali Devresi Düşük"),
    ("P031F", "Ateşleme D Kontrol Sinyali Devresi Yüksek"),
    ("P0320", "Ateşleme/Distribütör Motor Hızı Giriş Devresi"),
    ("P0321", "Ateşleme/Distribütör Motor Hızı Giriş Devresi Aralık/Performans"),
    ("P0322", "Ateşleme/Distribütör Motor Hızı Giriş Devresi Sinyal Yok"),
    ("P0323", "Ateşleme/Distribütör Motor Hızı Giriş Devresi Aralıklı"),
    ("P0324", "Vuruntu/Yanma Titreşimi Kontrol Sistemi Hatası"),
    ("P0325", "Vuruntu sensörü 1 devresi arızası (bank 1 veya tek sensör)"),
    ("P0326", "Vuruntu/Yanma Titreşim Sensörü A Devresi Aralık/Performans"),
    ("P0327", "Vuruntu/Yanma Titreşim Sensörü A Devresi Düşük"),
    ("P0328", "Vuruntu/Yanma Titreşim Sensörü A Devresi Yüksek"),
    ("P0329", "Vuruntu/Yanma Titreşim Sensörü A Devresi Aralıklı"),
    ("P032A", "Vuruntu/Yanma Titreşim Sensörü C Devresi"),
    ("P032B", "Vuruntu/Yanma Titreşim Sensörü C Devresi Aralık/Performans"),
    ("P032C", "Vuruntu/Yanma Titreşim Sensörü C Devresi Düşük"),
    ("P032D", "Vuruntu/Yanma Titreşim Sensörü C Devresi Yüksek"),
    ("P032E", "Vuruntu/Yanma Titreşim Sensörü C Devresi Aralıklı"),
    ("P032F", "Yanmalı Motor Yetersiz Tork Üretiyor"),
    ("P0330", "Vuruntu/Yanma Titreşim Sensörü B Devresi"),
    ("P0331", "Vuruntu/Yanma Titreşim Sensörü B Devresi Aralık/Performans"),
    ("P0332", "Vuruntu/Yanma Titreşim Sensörü B Devresi Düşük"),
    ("P0333", "Vuruntu/Yanma Titreşim Sensörü B Devresi Yüksek"),
    ("P0334", "Vuruntu/Yanma Titreşim Sensörü B Devresi Aralıklı"),
    ("P0335", "Krank mili konum sensörü A devresi arızası"),
    ("P0336", "Krank Mili Konum Sensörü A Devresi Aralık/Performans"),
    ("P0337", "Krank Mili Konum Sensörü A Devresi Düşük"),
    ("P0338", "Krank Mili Konum Sensörü A Devresi Yüksek"),
    ("P0339", "Krank Mili Konum Sensörü A Devresi Aralıklı"),
    ("P033A", "Vuruntu/Yanma Titreşim Sensörü D Devresi"),
    ("P033B", "Vuruntu/Yanma Titreşim Sensörü D Devresi Aralık/Performans"),
    ("P033C", "Vuruntu/Yanma Titreşim Sensörü D Devresi Düşük"),
    ("P033D", "Vuruntu/Yanma Titreşim Sensörü D Devresi Yüksek"),
    ("P033E", "Vuruntu/Yanma Titreşim Sensörü D Devresi Aralıklı"),
    ("P033F", "Krank Mili/Eksantrik Mili Senkronizasyon Kaybı"),
    ("P0340", "Eksantrik mili konum sensörü A devresi arızası (bank 1 veya tek sensör)"),
    ("P0341", "Eksantrik Mili Konum Sensörü A Devresi Aralık/Performans Bank 1 veya Tek Sensör"),
    ("P0342", "Eksantrik Mili Konum Sensörü A Devresi Düşük Bank 1 veya Tek Sensör"),
    ("P0343", "Eksantrik Mili Konum Sensörü A Devresi Yüksek Bank 1 veya Tek Sensör"),
    ("P0344", "Eksantrik Mili Konum Sensörü A Devresi Aralıklı Bank 1 veya Tek Sensör"),
    ("P0345", "Eksantrik Mili Konum Sensörü A Devresi Bank 2"),
    ("P0346", "Eksantrik Mili Konum Sensörü A Devresi Aralık/Performans Bank 2"),
    ("P0347", "Eksantrik Mili Konum Sensörü A Devresi Düşük Bank 2"),
    ("P0348", "Eksantrik Mili Konum Sensörü A Devresi Yüksek Bank 2"),
    ("P0349", "Eksantrik Mili Konum Sensörü A Devresi Aralıklı Bank 2"),
    ("P034A", "Krank Mili Konum Sensörü - Krank Mili Başlangıç Konumu Hatalı"),
    ("P034B", "Krank Mili Konum Sensörü - Krank Mili Dönüş Yönü Hatalı"),
    ("P034C", "İyon Algılama Sistemi Performansı"),
    ("P0350", "Ateşleme bobini primer/sekunder devre arızası"),
    ("P0351", "Ateşleme bobini A primer/sekunder devre arızası"),
    ("P0352", "Ateşleme bobini B primer/sekunder devre arızası"),
    ("P0353", "Ateşleme bobini C primer/sekunder devre arızası"),
    ("P0354", "Ateşleme bobini D primer/sekunder devre arızası"),
    ("P0355", "Ateşleme Bobini E Birincil Kontrol Devresi/Açık Devre"),
    ("P0356", "Ateşleme Bobini F Birincil Kontrol Devresi/Açık Devre"),
    ("P0357", "Ateşleme Bobini G Birincil Kontrol Devresi/Açık Devre"),
    ("P0358", "Ateşleme Bobini H Birincil Kontrol Devresi/Açık Devre"),
    ("P0359", "Ateşleme Bobini I Birincil Kontrol Devresi/Açık Devre"),
    ("P035A", "Ateşleme E Kontrol Sinyali Devresi/Açık Devre"),
    ("P035B", "Ateşleme E Kontrol Sinyali Devresi Düşük"),
    ("P035C", "Ateşleme E Kontrol Sinyali Devresi Yüksek"),
    ("P035D", "Ateşleme F Kontrol Sinyali Devresi/Açık Devre"),
    ("P035E", "Ateşleme F Kontrol Sinyali Devresi Düşük"),
    ("P035F", "Ateşleme F Kontrol Sinyali Devresi Yüksek"),
    ("P0360", "Ateşleme Bobini J Birincil Kontrol Devresi/Açık Devre"),
    ("P0361", "Ateşleme Bobini K Birincil Kontrol Devresi/Açık Devre"),
    ("P0362", "Ateşleme Bobini L Birincil Kontrol Devresi/Açık Devre"),
    ("P0363", "Ateşleme Hatası Algılandı - Yakıt Beslemesi Devre Dışı"),
    ("P0364", "DC/AC Dönüştürücü Kontrol Modülü Kontrol Devresi Aralık/Performans"),
    ("P0365", "Eksantrik Mili Konum Sensörü B Devresi Bank 1"),
    ("P0366", "Eksantrik Mili Konum Sensörü B Devresi Aralık/Performans Bank 1"),
    ("P0367", "Eksantrik Mili Konum Sensörü B Devresi Düşük Bank 1"),
    ("P0368", "Eksantrik Mili Konum Sensörü B Devresi Yüksek Bank 1"),
    ("P0369", "Eksantrik Mili Konum Sensörü B Devresi Aralıklı Bank 1"),
    ("P036A", "Ateşleme G Kontrol Sinyali Devresi/Açık Devre"),
    ("P036B", "Ateşleme G Kontrol Sinyali Devresi Düşük"),
    ("P036C", "Ateşleme G Kontrol Sinyali Devresi Yüksek"),
    ("P036D", "Ateşleme H Kontrol Sinyali Devresi/Açık Devre"),
    ("P036E", "Ateşleme H Kontrol Sinyali Devresi Düşük"),
    ("P036F", "Ateşleme H Kontrol Sinyali Devresi Yüksek"),
    ("P0370", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal A"),
    ("P0371", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal A Çok Fazla Darbe"),
    ("P0372", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal A Çok Az Darbe"),
    ("P0373", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal A Aralıklı/Düzensiz Darbeler"),
    ("P0374", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal A Darbe Yok"),
    ("P0375", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal B"),
    ("P0376", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal B Çok Fazla Darbe"),
    ("P0377", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal B Çok Az Darbe"),
    ("P0378", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal B Aralıklı/Düzensiz Darbeler"),
    ("P0379", "Zamanlama Referansı Yüksek Çözünürlüklü Sinyal B Darbe Yok"),
    ("P037A", "Kızdırma Bujisi/Isıtıcı Gösterge Kontrol Devresi Düşük"),
    ("P037B", "Kızdırma Bujisi/Isıtıcı Gösterge Kontrol Devresi Yüksek"),
    ("P037C", "Soğuk Başlatma Eksantrik Mili Profili Sistemi Performansı"),
    ("P037D", "Kızdırma Bujisi Algılama Devresi"),
    ("P037E", "Kızdırma Bujisi Algılama Devresi Düşük"),
    ("P037F", "Kızdırma Bujisi Algılama Devresi Yüksek"),
    ("P0380", "Kızdırma Bujisi/Isıtıcı Devresi A"),
    ("P0381", "Kızdırma Bujisi/Isıtıcı Gösterge Kontrol Devresi/Açık Devre"),
    ("P0382", "Kızdırma Bujisi/Isıtıcı Devresi B"),
    ("P0383", "Kızdırma Bujisi Kontrol Modülü 1 Kontrol Devresi Düşük"),
    ("P0384", "Kızdırma Bujisi Kontrol Modülü 1 Kontrol Devresi Yüksek"),
    ("P0385", "Krank Mili Konum Sensörü B Devresi"),
    ("P0386", "Krank Mili Konum Sensörü B Devresi Aralık/Performans"),
    ("P0387", "Krank Mili Konum Sensörü B Devresi Düşük"),
    ("P0388", "Krank Mili Konum Sensörü B Devresi Yüksek"),
    ("P0389", "Krank Mili Konum Sensörü B Devresi Aralıklı"),
    ("P038A", "Ateşleme I Kontrol Sinyali Devresi/Açık Devre"),
    ("P038B", "Ateşleme I Kontrol Sinyali Devresi Düşük"),
    ("P038C", "Ateşleme I Kontrol Sinyali Devresi Yüksek"),
    ("P038D", "Ateşleme J Kontrol Sinyali Devresi/Açık Devre"),
    ("P038E", "Ateşleme J Kontrol Sinyali Devresi Düşük"),
    ("P038F", "Ateşleme J Kontrol Sinyali Devresi Yüksek"),
    ("P0390", "Eksantrik Mili Konum Sensörü B Devresi Bank 2"),
    ("P0391", "Eksantrik Mili Konum Sensörü B Devresi Aralık/Performans Bank 2"),
    ("P0392", "Eksantrik Mili Konum Sensörü B Devresi Düşük Bank 2"),
    ("P0393", "Eksantrik Mili Konum Sensörü B Devresi Yüksek Bank 2"),
    ("P0394", "Eksantrik Mili Konum Sensörü B Devresi Aralıklı Bank 2"),
    ("P0395", "Silindir 1 Basınç Sensörü Devresi"),
    ("P0396", "Silindir 1 Basınç Sensörü Devresi Aralık/Performans"),
    ("P0397", "Silindir 1 Basınç Sensörü Devresi Düşük"),
    ("P0398", "Silindir 1 Basınç Sensörü Devresi Yüksek"),
    ("P0399", "Silindir 1 Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P039A", "Silindir 1 Basınç Çok Düşük"),
    ("P039B", "Silindir 1 Basınç Çok Yüksek"),
    ("P039C", "Silindir 1 Basınç Sapması Düşük"),
    ("P039D", "Silindir 1 Basınç Sapması Yüksek"),
    ("P039E", "Silindir 1 Yanma Performansı"),
    ("P039F", "Silindir 2 Basınç Sensörü Devresi"),
    ("P03A0", "Silindir 2 Basınç Sensörü Devresi Aralık/Performans"),
    ("P03A1", "Silindir 2 Basınç Sensörü Devresi Düşük"),
    ("P03A2", "Silindir 2 Basınç Sensörü Devresi Yüksek"),
    ("P03A3", "Silindir 2 Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P03A4", "Silindir 2 Basınç Çok Düşük"),
    ("P03A5", "Silindir 2 Basınç Çok Yüksek"),
    ("P03A6", "Silindir 2 Basınç Sapması Düşük"),
    ("P03A7", "Silindir 2 Basınç Sapması Yüksek"),
    ("P03A8", "Silindir 2 Yanma Performansı"),
    ("P03A9", "Silindir 3 Basınç Sensörü Devresi"),
    ("P03AA", "Silindir 3 Basınç Sensörü Devresi Aralık/Performans"),
    ("P03AB", "Silindir 3 Basınç Sensörü Devresi Düşük"),
    ("P03AC", "Silindir 3 Basınç Sensörü Devresi Yüksek"),
    ("P03AD", "Silindir 3 Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P03AE", "Silindir 3 Basınç Çok Düşük"),
    ("P03AF", "Silindir 3 Basınç Çok Yüksek"),
    ("P03B0", "Silindir 3 Basınç Sapması Düşük"),
    ("P03B1", "Silindir 3 Basınç Sapması Yüksek"),
    ("P03B2", "Silindir 3 Yanma Performansı"),
    ("P03B3", "Silindir 4 Basınç Sensörü Devresi"),
    ("P03B4", "Silindir 4 Basınç Sensörü Devresi Aralık/Performans"),
    ("P03B5", "Silindir 4 Basınç Sensörü Devresi Düşük"),
    ("P03B6", "Silindir 4 Basınç Sensörü Devresi Yüksek"),
    ("P03B7", "Silindir 4 Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P03B8", "Silindir 4 Basınç Çok Düşük"),
    ("P03B9", "Silindir 4 Basınç Çok Yüksek"),
    ("P03BA", "Silindir 4 Basınç Sapması Düşük"),
    ("P03BB", "Silindir 4 Basınç Sapması Yüksek"),
    ("P03BC", "Silindir 4 Yanma Performansı"),
    ("P03BD", "Silindir 5 Basınç Sensörü Devresi"),
    ("P03BE", "Silindir 5 Basınç Sensörü Devresi Aralık/Performans"),
    ("P03BF", "Silindir 5 Basınç Sensörü Devresi Düşük"),
    ("P03C0", "Silindir 5 Basınç Sensörü Devresi Yüksek"),
    ("P03C1", "Silindir 5 Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P03C2", "Silindir 5 Basınç Çok Düşük"),
    ("P03C3", "Silindir 5 Basınç Çok Yüksek"),
    ("P03C4", "Silindir 5 Basınç Sapması Düşük"),
    ("P03C5", "Silindir 5 Basınç Sapması Yüksek"),
    ("P03C6", "Silindir 5 Yanma Performansı"),
    ("P03C7", "Silindir 6 Basınç Sensörü Devresi"),
    ("P03C8", "Silindir 6 Basınç Sensörü Devresi Aralık/Performans"),
    ("P03C9", "Silindir 6 Basınç Sensörü Devresi Düşük"),
    ("P03CA", "Silindir 6 Basınç Sensörü Devresi Yüksek"),
    ("P03CB", "Silindir 6 Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P03CC", "Silindir 6 Basınç Çok Düşük"),
    ("P03CD", "Silindir 6 Basınç Çok Yüksek"),
    ("P03CE", "Silindir 6 Basınç Sapması Düşük"),
    ("P03CF", "Silindir 6 Basınç Sapması Yüksek"),
    ("P03D0", "Silindir 6 Yanma Performansı"),
    ("P03D1", "Silindir 7 Basınç Sensörü Devresi"),
    ("P03D2", "Silindir 7 Basınç Sensörü Devresi Aralık/Performans"),
    ("P03D3", "Silindir 7 Basınç Sensörü Devresi Düşük"),
    ("P03D4", "Silindir 7 Basınç Sensörü Devresi Yüksek"),
    ("P03D5", "Silindir 7 Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P03D6", "Silindir 7 Basınç Çok Düşük"),
    ("P03D7", "Silindir 7 Basınç Çok Yüksek"),
    ("P03D8", "Silindir 7 Basınç Sapması Düşük"),
    ("P03D9", "Silindir 7 Basınç Sapması Yüksek"),
    ("P03DA", "Silindir 7 Yanma Performansı"),
    ("P03DB", "Silindir 8 Basınç Sensörü Devresi"),
    ("P03DC", "Silindir 8 Basınç Sensörü Devresi Aralık/Performans"),
    ("P03DD", "Silindir 8 Basınç Sensörü Devresi Düşük"),
    ("P03DE", "Silindir 8 Basınç Sensörü Devresi Yüksek"),
    ("P03DF", "Silindir 8 Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P03E0", "Silindir 8 Basınç Çok Düşük"),
    ("P03E1", "Silindir 8 Basınç Çok Yüksek"),
    ("P03E2", "Silindir 8 Basınç Sapması Düşük"),
    ("P03E3", "Silindir 8 Basınç Sapması Yüksek"),
    ("P03E4", "Silindir 8 Yanma Performansı"),
    ("P03E5", "A Eksantrik Mili Konum Aktüatörü Konum Sensörü C Devresi Bank 1"),
    ("P03E6", "A Eksantrik Mili Konum Aktüatörü Konum Sensörü C Aralık/Performans Bank 1"),
    ("P03E7", "A Eksantrik Mili Konum Aktüatörü Konum Sensörü C Devresi Düşük Bank 1"),
    ("P03E8", "A Eksantrik Mili Konum Aktüatörü Konum Sensörü C Devresi Yüksek Bank 1"),
    ("P03E9", "A Eksantrik Mili Profili Aktüatörü Konum Sensörü A Öğrenme Sınırını Aştı"),
    ("P03EA", "A Eksantrik Mili Profili Aktüatörü Konum Sensörü B Öğrenme Sınırını Aştı"),
    ("P03EB", "A Eksantrik Mili Profili Aktüatörü Konum Sensörü C Öğrenme Sınırını Aştı"),
    ("P03EC", "A Eksantrik Mili Profili Aktüatörü C Kontrol Devresi/Açık Devre Bank 1"),
    ("P03ED", "A Eksantrik Mili Profili Aktüatörü C Kontrol Devresi Düşük Bank 1"),
    ("P03EE", "A Eksantrik Mili Profili Aktüatörü C Kontrol Devresi Yüksek Bank 1"),
    ("P03EF", "A Eksantrik Mili Profili Aktüatörü C Kontrol Performansı/Kapalı Takılı Kaldı Bank 1"),
    ("P03F0", "A Eksantrik Mili Profili Aktüatörü C Kontrol Açık Takılı Kaldı Bank 1"),
    ("P03F1", "B Eksantrik Mili Profili Aktüatörü C Kontrol Devresi/Açık Devre Bank 1"),
    ("P03F2", "B Eksantrik Mili Profili Aktüatörü C Kontrol Devresi Düşük Bank 1"),
    ("P03F3", "B Eksantrik Mili Profili Aktüatörü C Kontrol Devresi Yüksek Bank 1"),
    ("P03F4", "B Eksantrik Mili Profili Aktüatörü C Kontrol Performansı/Kapalı Takılı Kaldı Bank 1"),
    ("P03F5", "B Eksantrik Mili Profili Aktüatörü C Kontrol Açık Takılı Kaldı Bank 1"),
    ("P03F6", "B Eksantrik Mili Konum Aktüatörü Konum Sensörü C Devresi Bank 1"),
    ("P03F7", "B Eksantrik Mili Konum Aktüatörü Konum Sensörü C Aralık/Performans Bank 1"),
    ("P03F8", "B Eksantrik Mili Konum Aktüatörü Konum Sensörü C Devresi Düşük Bank 1"),
    ("P03F9", "B Eksantrik Mili Konum Aktüatörü Konum Sensörü C Devresi Yüksek Bank 1"),
    ("P03FA", "Ateşleme K Kontrol Sinyali Devresi/Açık Devre"),
    ("P03FB", "Ateşleme K Kontrol Sinyali Devresi Düşük"),
    ("P03FC", "Ateşleme K Kontrol Sinyali Devresi Yüksek"),
    ("P03FD", "Ateşleme L Kontrol Sinyali Devresi/Açık Devre"),
    ("P03FE", "Ateşleme L Kontrol Sinyali Devresi Düşük"),
    ("P03FF", "Ateşleme L Kontrol Sinyali Devresi Yüksek"),
    ("P0400", "Egzoz gaz devridaim (EGR) akış arızası"),
    ("P0401", "Egzoz gaz devridaim (EGR) akışı yetersiz algılandı"),
    ("P0402", "Egzoz gaz devridaim (EGR) akışı aşırı algılandı"),
    ("P0403", "EGR A Kontrol Devresi/Açık Devre"),
    ("P0404", "EGR A Kontrol Devresi Aralık/Performans"),
    ("P0405", "EGR Sensörü A Devresi Düşük"),
    ("P0406", "EGR Sensörü A Devresi Yüksek"),
    ("P0407", "EGR Sensörü B Devresi Düşük"),
    ("P0408", "EGR Sensörü B Devresi Yüksek"),
    ("P0409", "EGR Sensörü A Devresi"),
    ("P040A", "EGR Sıcaklık Sensörü A Devresi"),
    ("P040B", "EGR Sıcaklık Sensörü A Devresi Aralık/Performans"),
    ("P040C", "EGR Sıcaklık Sensörü A Devresi Düşük"),
    ("P040D", "EGR Sıcaklık Sensörü A Devresi Yüksek"),
    ("P040E", "EGR Sıcaklık Sensörü A Devresi Aralıklı/Düzensiz"),
    ("P040F", "EGR Sıcaklık Sensörü A/B Korelasyonu"),
    ("P0410", "İkincil Hava Sistemi A"),
    ("P0411", "İkincil Hava Sistemi A Yanlış Akış Algılandı"),
    ("P0412", "İkincil Hava Sistemi Anahtarlama Valfi A Devresi"),
    ("P0413", "İkincil Hava Sistemi Anahtarlama Valfi A Devresi Açık"),
    ("P0414", "İkincil Hava Sistemi Anahtarlama Valfi A Devresi Kısa Devre"),
    ("P0415", "İkincil Hava Sistemi Anahtarlama Valfi B Devresi"),
    ("P0416", "İkincil Hava Sistemi Anahtarlama Valfi B Devresi Açık"),
    ("P0417", "İkincil Hava Sistemi Anahtarlama Valfi B Devresi Kısa Devre"),
    ("P0418", "İkincil Hava Sistemi Kontrolü A Devresi"),
    ("P0419", "İkincil Hava Sistemi Kontrolü B Devresi"),
    ("P041A", "EGR Sıcaklık Sensörü B Devresi"),
    ("P041B", "EGR Sıcaklık Sensörü B Devresi Aralık/Performans"),
    ("P041C", "EGR Sıcaklık Sensörü B Devresi Düşük"),
    ("P041D", "EGR Sıcaklık Sensörü B Devresi Yüksek"),
    ("P041E", "EGR Sıcaklık Sensörü B Devresi Aralıklı/Düzensiz"),
    ("P041F", "İkincil Hava Sistemi Anahtarlama Valfi A Devresi Düşük"),
    ("P0420", "Katalizör sistemi verimi eşik altında (bank 1)"),
    ("P0421", "Katalizör 1 Verimi Eşik Değerin Altında Bank 1"),
    ("P0422", "Katalizör 2 Verimi Eşik Değerin Altında Bank 1"),
    ("P0423", "Isıtmalı Katalizör Verimi Eşik Değerin Altında Bank 1"),
    ("P0424", "Isıtmalı Katalizör Sıcaklığı Eşik Değerin Altında Bank 1"),
    ("P0425", "Katalizör Sıcaklık Sensörü Devresi Bank 1 Sensör 1"),
    ("P0426", "Katalizör Sıcaklık Sensörü Devresi Aralık/Performans Bank 1 Sensör 1"),
    ("P0427", "Katalizör Sıcaklık Sensörü Devresi Düşük Bank 1 Sensör 1"),
    ("P0428", "Katalizör Sıcaklık Sensörü Devresi Yüksek Bank 1 Sensör 1"),
    ("P0429", "Katalizör Isıtıcı Kontrol Devresi/Açık Devre Bank 1"),
    ("P042A", "Katalizör Sıcaklık Sensörü Devresi Bank 1 Sensör 2"),
    ("P042B", "Katalizör Sıcaklık Sensörü Devresi Aralık/Performans Bank 1 Sensör 2"),
    ("P042C", "Katalizör Sıcaklık Sensörü Devresi Düşük Bank 1 Sensör 2"),
    ("P042D", "Katalizör Sıcaklık Sensörü Devresi Yüksek Bank 1 Sensör 2"),
    ("P042E", "EGR A Kontrolü Açık Takılı Kaldı"),
    ("P042F", "EGR A Kontrolü Kapalı Takılı Kaldı"),
    ("P0430", "Katalizör sistemi verimi eşik altında (bank 2)"),
    ("P0431", "Katalizör 1 Verimi Eşik Değerin Altında Bank 2"),
    ("P0432", "Katalizör 2 Verimi Eşik Değerin Altında Bank 2"),
    ("P0433", "Isıtmalı Katalizör Verimi Eşik Değerin Altında Bank 2"),
    ("P0434", "Isıtmalı Katalizör Sıcaklığı Eşik Değerin Altında Bank 2"),
    ("P0435", "Katalizör Sıcaklık Sensörü Devresi Bank 2 Sensör 1"),
    ("P0436", "Katalizör Sıcaklık Sensörü Devresi Aralık/Performans Bank 2 Sensör 1"),
    ("P0437", "Katalizör Sıcaklık Sensörü Devresi Düşük Bank 2 Sensör 1"),
    ("P0438", "Katalizör Sıcaklık Sensörü Devresi Yüksek Bank 2 Sensör 1"),
    ("P0439", "Katalizör Isıtıcı Kontrol Devresi/Açık Devre Bank 2"),
    ("P043A", "Katalizör Sıcaklık Sensörü Devresi Bank 2 Sensör 2"),
    ("P043B", "Katalizör Sıcaklık Sensörü Devresi Aralık/Performans Bank 2 Sensör 2"),
    ("P043C", "Katalizör Sıcaklık Sensörü Devresi Düşük Bank 2 Sensör 2"),
    ("P043D", "Katalizör Sıcaklık Sensörü Devresi Yüksek Bank 2 Sensör 2"),
    ("P043E", "EVAP Sistemi Kaçak Algılama Referans Orifisi Düşük Akış"),
    ("P043F", "EVAP Sistemi Kaçak Algılama Referans Orifisi Yüksek Akış"),
    ("P0440", "Evaporatif emisyon kontrol sistemi arızası"),
    ("P0441", "Evaporatif emisyon kontrol sistemi yanlış purj akışı"),
    ("P0442", "Evaporatif emisyon sisteminde kaçak algılandı (küçük kaçak)"),
    ("P0443", "Evaporatif emisyon kontrol sistemi purj kontrol valfi devresi"),
    ("P0444", "EVAP Sistemi Tahliye Kontrol Valfi A Devresi Açık"),
    ("P0445", "EVAP Sistemi Tahliye Kontrol Valfi A Devresi Kısa Devre"),
    ("P0446", "Evaporatif emisyon kontrol sistemi havalandırma kontrol devresi"),
    ("P0447", "EVAP Sistemi Havalandırma Kontrol Devresi Açık"),
    ("P0448", "EVAP Sistemi Havalandırma Kontrol Devresi Kısa Devre"),
    ("P0449", "EVAP Sistemi Havalandırma Valfi Kontrol Devresi/Açık Devre"),
    ("P044A", "EGR Sensörü C Devresi"),
    ("P044B", "EGR Sensörü C Devresi Aralık/Performans"),
    ("P044C", "EGR Sensörü C Devresi Düşük"),
    ("P044D", "EGR Sensörü C Devresi Yüksek"),
    ("P044E", "EGR Sensörü C Devresi Aralıklı/Düzensiz"),
    ("P044F", "İkincil Hava Sistemi Anahtarlama Valfi A Devresi Yüksek"),
    ("P0450", "EVAP Sistemi Basınç Sensörü/Şalteri A Devresi"),
    ("P0451", "EVAP Sistemi Basınç Sensörü/Şalteri A Devresi Aralık/Performans"),
    ("P0452", "EVAP Sistemi Basınç Sensörü/Şalteri A Devresi Düşük"),
    ("P0453", "EVAP Sistemi Basınç Sensörü/Şalteri A Devresi Yüksek"),
    ("P0454", "EVAP Sistemi Basınç Sensörü/Şalteri A Devresi Aralıklı"),
    ("P0455", "Evaporatif emisyon sisteminde kaçak algılandı (büyük kaçak)"),
    ("P0456", "Evaporatif emisyon sisteminde kaçak algılandı (çok küçük kaçak)"),
    ("P0457", "EVAP Sisteminde Kaçak Algılandı (Yakıt Kapağı Gevşek/Açık)"),
    ("P0458", "EVAP Sistemi Purj Kontrol Valfi A Devresi Düşük"),
    ("P0459", "EVAP Sistemi Purj Kontrol Valfi A Devresi Yüksek"),
    ("P045A", "EGR B Kontrol Devresi"),
    ("P045B", "EGR B Kontrol Devresi Aralık/Performans"),
    ("P045C", "EGR B Kontrol Devresi Düşük"),
    ("P045D", "EGR B Kontrol Devresi Yüksek"),
    ("P045E", "EGR B Kontrolü Açık Takılı Kaldı"),
    ("P045F", "EGR B Kontrolü Kapalı Takılı Kaldı"),
    ("P0460", "Yakıt Seviye Sensörü A Devresi"),
    ("P0461", "Yakıt Seviye Sensörü A Devresi Aralık/Performans"),
    ("P0462", "Yakıt Seviye Sensörü A Devresi Düşük"),
    ("P0463", "Yakıt Seviye Sensörü A Devresi Yüksek"),
    ("P0464", "Yakıt Seviye Sensörü A Devresi Aralıklı"),
    ("P0465", "EVAP Purj Akış Sensörü Devresi"),
    ("P0466", "EVAP Purj Akış Sensörü Devresi Aralık/Performans"),
    ("P0467", "EVAP Purj Akış Sensörü Devresi Düşük"),
    ("P0468", "EVAP Purj Akış Sensörü Devresi Yüksek"),
    ("P0469", "EVAP Purj Akış Sensörü Devresi Aralıklı"),
    ("P046A", "Katalizör Sıcaklık Sensörü 1/2 Korelasyonu Bank 1"),
    ("P046B", "Katalizör Sıcaklık Sensörü 1/2 Korelasyonu Bank 2"),
    ("P046C", "EGR Sensörü A Devresi Aralık/Performans"),
    ("P046D", "EGR Sensörü A Devresi Aralıklı/Düzensiz"),
    ("P046E", "EGR Sensörü B Devresi Aralık/Performans"),
    ("P046F", "EGR Sensörü B Devresi Aralıklı/Düzensiz"),
    ("P0470", "Egzoz Basınç Sensörü A Devresi"),
    ("P0471", "Egzoz Basınç Sensörü A Devresi Aralık/Performans"),
    ("P0472", "Egzoz Basınç Sensörü A Devresi Düşük"),
    ("P0473", "Egzoz Basınç Sensörü A Devresi Yüksek"),
    ("P0474", "Egzoz Basınç Sensörü A Devresi Aralıklı/Düzensiz"),
    ("P0475", "Egzoz Basınç Kontrol Valfi A"),
    ("P0476", "Egzoz Basınç Kontrol Valfi A Aralık/Performans"),
    ("P0477", "Egzoz Basınç Kontrol Valfi A Düşük"),
    ("P0478", "Egzoz Basınç Kontrol Valfi A Yüksek"),
    ("P0479", "Egzoz Basınç Kontrol Valfi A Aralıklı"),
    ("P047A", "Egzoz Basınç Sensörü B Devresi"),
    ("P047B", "Egzoz Basınç Sensörü B Devresi Aralık/Performans"),
    ("P047C", "Egzoz Basınç Sensörü B Devresi Düşük"),
    ("P047D", "Egzoz Basınç Sensörü B Devresi Yüksek"),
    ("P047E", "Egzoz Basınç Sensörü B Devresi Aralıklı/Düzensiz"),
    ("P047F", "Egzoz Basınç Kontrol Valfi A Açık Takılı Kaldı"),
    ("P0480", "Fan 1 Kontrol Devresi"),
    ("P0481", "Fan 2 Kontrol Devresi"),
    ("P0482", "Fan 3 Kontrol Devresi"),
    ("P0483", "Fan Mantıksal Tutarlılık Kontrolü"),
    ("P0484", "Fan Devresi Akımı Yüksek"),
    ("P0485", "Fan Güç/Toprak Devresi"),
    ("P0486", "EGR Sensörü B Devresi"),
    ("P0487", "EGR Gaz Kelebeği Kontrol Devresi A/Açık"),
    ("P0488", "EGR Gaz Kelebeği Kontrol Devresi A Aralık/Performans"),
    ("P0489", "EGR A Kontrol Devresi Düşük"),
    ("P048A", "Egzoz Basınç Kontrol Valfi A Kapalı Takılı Kaldı"),
    ("P048B", "Egzoz Basınç Kontrol Valfi A Konum Sensörü/Şalteri Devresi"),
    ("P048C", "Egzoz Basınç Kontrol Valfi A Konum Sensörü/Şalteri Devresi Aralık/Performans"),
    ("P048D", "Egzoz Basınç Kontrol Valfi A Konum Sensörü/Şalteri Devresi Düşük"),
    ("P048E", "Egzoz Basınç Kontrol Valfi A Konum Sensörü/Şalteri Devresi Yüksek"),
    ("P048F", "Egzoz Basınç Kontrol Valfi A Konum Sensörü/Şalteri Devresi Aralıklı/Düzensiz"),
    ("P0490", "EGR A Kontrol Devresi Yüksek"),
    ("P0491", "İkincil Hava Sistemi Yetersiz Akış Bank 1"),
    ("P0492", "İkincil Hava Sistemi Yetersiz Akış Bank 2"),
    ("P0493", "Fan Aşırı Hız"),
    ("P0494", "Fan 1 Düşük Hız"),
    ("P0495", "Fan 1 Aşırı Hız"),
    ("P0496", "EVAP Sistemi Yüksek Purj Akışı"),
    ("P0497", "EVAP Sistemi Düşük Purj Akışı"),
    ("P0498", "EVAP Sistemi Havalandırma Valfi Kontrol Devresi Düşük"),
    ("P0499", "EVAP Sistemi Havalandırma Valfi Kontrol Devresi Yüksek"),
    ("P049A", "EGR B Akışı"),
    ("P049B", "EGR B Yetersiz Akış Algılandı"),
    ("P049C", "EGR B Aşırı Akış Algılandı"),
    ("P049D", "EGR A Kontrol Konumu Öğrenme Sınırını Aştı"),
    ("P049E", "EGR B Kontrol Konumu Öğrenme Sınırını Aştı"),
    ("P049F", "Egzoz Basınç Kontrol Valfi B"),
    ("P04A0", "Egzoz Basınç Kontrol Valfi B Aralık/Performans"),
    ("P04A1", "Egzoz Basınç Kontrol Valfi B Düşük"),
    ("P04A2", "Egzoz Basınç Kontrol Valfi B Yüksek"),
    ("P04A3", "Egzoz Basınç Kontrol Valfi B Aralıklı"),
    ("P04A4", "Egzoz Basınç Kontrol Valfi B Açık Takılı Kaldı"),
    ("P04A5", "Egzoz Basınç Kontrol Valfi B Kapalı Takılı Kaldı"),
    ("P04A6", "Egzoz Basınç Kontrol Valfi B Konum Sensörü/Şalteri Devresi"),
    ("P04A7", "Egzoz Basınç Kontrol Valfi B Konum Sensörü/Şalteri Devresi Aralık/Performans"),
    ("P04A8", "Egzoz Basınç Kontrol Valfi B Konum Sensörü/Şalteri Devresi Düşük"),
    ("P04A9", "Egzoz Basınç Kontrol Valfi B Konum Sensörü/Şalteri Devresi Yüksek"),
    ("P04AA", "Egzoz Basınç Kontrol Valfi B Konum Sensörü/Şalteri Devresi Aralıklı/Düzensiz"),
    ("P04AB", "EVAP Sistemi Purj Kontrol Valfi B Devresi/Açık Devre"),
    ("P04AC", "EVAP Sistemi Purj Kontrol Valfi B Devresi Düşük"),
    ("P04AD", "EVAP Sistemi Purj Kontrol Valfi B Devresi Yüksek"),
    ("P04AE", "EVAP Sistemi Purj Kontrol Valfi B Performans/Açık Takılı Kaldı"),
    ("P04AF", "EVAP Sistemi Purj Kontrol Valfi B Kapalı Takılı Kaldı"),
    ("P04B0", "Yakıt Dolum Buharı Kontrol Valfi Devresi/Açık Devre"),
    ("P04B1", "Yakıt Dolum Buharı Kontrol Valfi Devresi Düşük"),
    ("P04B2", "Yakıt Dolum Buharı Kontrol Valfi Devresi Yüksek"),
    ("P04B3", "Yakıt Dolum Buharı Kontrol Valfi Performansı/Açık Takılı Kaldı"),
    ("P04B4", "Yakıt Dolum Buharı Kontrol Valfi Kapalı Takılı Kaldı"),
    ("P04B5", "Yakıt Dolum Kapağı Açık Takılı Kaldı"),
    ("P04B6", "Yakıt Dolum Kapağı Kapalı Takılı Kaldı"),
    ("P04B7", "Yakıt Dolum Kapağı Konum Sensörü/Şalteri Devresi Aralıklı/Düzensiz"),
    ("P04B8", "Yakıt Dolum Kapağı Konum Sensörü/Şalteri Devresi"),
    ("P04B9", "Yakıt Dolum Kapağı Konum Sensörü/Şalteri Devresi Düşük"),
    ("P04BA", "Yakıt Dolum Kapağı Konum Sensörü/Şalteri Devresi Yüksek"),
    ("P04BB", "Yakıt Dolum Kapağı Kilit Kontrol Devresi/Açık Devre"),
    ("P04BC", "Yakıt Dolum Kapağı Kilit Kontrolü Aralık/Performans"),
    ("P04BD", "Yakıt Dolum Kapağı Kilit Kontrol Devresi Düşük"),
    ("P04BE", "Yakıt Dolum Kapağı Kilit Kontrol Devresi Yüksek"),
    ("P04BF", "Yakıt Dolum Kapağı Kilit Açma Kontrol Devresi/Açık Devre"),
    ("P04C0", "Yakıt Dolum Kapağı Kilit Açma Kontrolü Aralık/Performans"),
    ("P04C1", "Yakıt Dolum Kapağı Kilit Açma Kontrol Devresi Düşük"),
    ("P04C2", "Yakıt Dolum Kapağı Kilit Açma Kontrol Devresi Yüksek"),
    ("P04C3", "Yakıt Dolum Kapağı Kilit Konum Sensörü/Şalteri Devresi"),
    ("P04C4", "Yakıt Dolum Kapağı Kilit Konum Sensörü/Şalteri Devresi Aralık/Performans"),
    ("P04C5", "Yakıt Dolum Kapağı Kilit Konum Sensörü/Şalteri Devresi Düşük"),
    ("P04C6", "Yakıt Dolum Kapağı Kilit Konum Sensörü/Şalteri Devresi Yüksek"),
    ("P04C7", "Yakıt Dolum Kapağı Kilit Konum Sensörü/Şalteri Devresi Aralıklı/Düzensiz"),
    ("P04C8", "Yakıt Dolum Kapağı Açma İsteği Sensörü/Şalteri Devresi"),
    ("P04C9", "Yakıt Dolum Kapağı Açma İsteği Sensörü/Şalteri Performansı/Kapalı Takılı Kaldı"),
    ("P04CA", "Yakıt Dolum Kapağı Açma İsteği Sensörü/Şalteri Devresi Düşük"),
    ("P04CB", "Yakıt Dolum Kapağı Açma İsteği Sensörü/Şalteri Devresi Yüksek"),
    ("P04CC", "Yakıt Dolum Kapağı Açma İsteği Sensörü/Şalteri Devresi Aralıklı/Düzensiz"),
    ("P04CD", "Yakıt Dolum Kapağı Açma İsteği Sensörü/Şalteri Açık Takılı Kaldı"),
    ("P04CE", "EGR Sıcaklık Sensörü C Devresi"),
    ("P04CF", "EGR Sıcaklık Sensörü C Devresi Aralık/Performans"),
    ("P04D0", "EGR Sıcaklık Sensörü C Devresi Düşük"),
    ("P04D1", "EGR Sıcaklık Sensörü C Devresi Yüksek"),
    ("P04D2", "EGR Sıcaklık Sensörü C Devresi Aralıklı/Düzensiz"),
    ("P04D3", "Egzoz Freni Giriş Devresi"),
    ("P04D4", "Egzoz Freni Giriş Devresi Aralık/Performans"),
    ("P04D5", "Egzoz Freni Giriş Devresi Düşük"),
    ("P04D6", "Egzoz Freni Giriş Devresi Yüksek"),
    ("P04D7", "Egzoz Freni Giriş Devresi Aralıklı/Düzensiz"),
    ("P04D8", "Kapalı Çevrim EGR Kontrolüne Giriş Süresi Aşırı Uzun"),
    ("P04D9", "Kapalı Çevrim EGR Kontrolü Limitte - Akış Çok Düşük"),
    ("P04DA", "Kapalı Çevrim EGR Kontrolü Limitte - Akış Çok Yüksek"),
    ("P04DB", "Karter Havalandırma Sistemi Bağlantısı Kesik"),
    ("P04DC", "Yakıt Dolum Kapağı Konum Sensörü/Şalteri Devresi Aralık/Performans"),
    ("P04DD", "Soğuk Başlatma EGR A Yetersiz Akış Algılandı"),
    ("P04DE", "Soğuk Başlatma EGR A Aşırı Akış Algılandı"),
    ("P04DF", "EVAP Sistemi Purj Kontrol Valfi A Performans/Açık Takılı Kaldı"),
    ("P04E0", "EVAP Sistemi Purj Kontrol Valfi A Kapalı Takılı Kaldı"),
    ("P04E1", "Karter Havalandırma Hortumu Bağlantı Sensörü Devresi"),
    ("P04E2", "Karter Havalandırma Hortumu Bağlantı Sensörü Devresi Düşük"),
    ("P04E3", "Karter Havalandırma Hortumu Bağlantı Sensörü Devresi Yüksek"),
    ("P04E4", "Karter Havalandırma Hortumu Bağlantı Sensörü Devresi Aralıklı/Düzensiz"),
    ("P04E5", "EGR Sıcaklık Sensörü D Devresi"),
    ("P04E6", "EGR Sıcaklık Sensörü D Devresi Aralık/Performans"),
    ("P04E7", "EGR Sıcaklık Sensörü D Devresi Düşük"),
    ("P04E8", "EGR Sıcaklık Sensörü D Devresi Yüksek"),
    ("P04E9", "EGR Sıcaklık Sensörü D Devresi Aralıklı/Düzensiz"),
    ("P04EA", "EVAP Sisteminde Küçük Kaçak Algılandı - Yakıt Tankı Tarafı"),
    ("P04EB", "EVAP Sisteminde Küçük Kaçak Algılandı - Temiz Hava Tarafı"),
    ("P04EC", "EVAP Sisteminde Büyük Kaçak Algılandı - Yakıt Tankı Tarafı"),
    ("P04ED", "EVAP Sisteminde Büyük Kaçak Algılandı - Temiz Hava Tarafı"),
    ("P04EE", "EVAP Sisteminde Çok Küçük Kaçak Algılandı - Temiz Hava Tarafı"),
    ("P04EF", "EVAP Sisteminde Çok Küçük Kaçak Algılandı - Temiz Hava Tarafı"),
    ("P04F0", "EVAP Sistemi Yüksek Yük Purj Hattı A Performansı"),
    ("P04F1", "EVAP Sistemi Purj Hattı Performansı"),
    ("P04F2", "Katalizör Isıtıcı Besleme Gerilimi Bank 1"),
    ("P04F3", "Katalizör Isıtıcı Besleme Gerilimi Bank 2"),
    ("P04F4", "Katalizör Isıtıcı Devresi Düşük Bank 1"),
    ("P04F5", "Katalizör Isıtıcı Devresi Düşük Bank 2"),
    ("P04F6", "Katalizör Isıtıcı Devresi Yüksek Bank 1"),
    ("P04F7", "Katalizör Isıtıcı Devresi Yüksek Bank 2"),
    ("P04F8", "Katalizör Isıtıcı Devresi Aralıklı Bank 1"),
    ("P04F9", "Katalizör Isıtıcı Devresi Aralıklı Bank 2"),
    ("P04FA", "EGR A Kontrolü Sıcaklığı Çok Yüksek"),
    ("P04FB", "Karter Havalandırma Hortumu Bağlantı Sensörü Aralık/Performans"),
    ("P04FC", "Karter Havalandırma Sistemi Performansı"),
    ("P04FD", "EGR Aktüatörü A Kontrol İşlemcisi Performansı"),
    ("P04FE", "Katalizör Isıtıcı Devresi Performansı Bank 1"),
    ("P04FF", "Katalizör Isıtıcı Devresi Performansı Bank 2"),
    ("P0500", "Araç hız sensörü arızası"),
    ("P0501", "Araç Hız Sensörü A Devresi Aralık/Performans"),
    ("P0502", "Araç Hız Sensörü A Devresi Düşük"),
    ("P0503", "Araç Hız Sensörü A Devresi Aralıklı/Düzensiz/Yüksek"),
    ("P0504", "Fren Şalteri A/B Korelasyonu"),
    ("P0505", "Rölanti kontrol sistemi arızası"),
    ("P0506", "Rölanti kontrol sistemi devri beklenenden düşük"),
    ("P0507", "Rölanti kontrol sistemi devri beklenenden yüksek"),
    ("P0508", "Rölanti Hava Kontrol Sistemi Devresi Düşük"),
    ("P0509", "Rölanti Hava Kontrol Sistemi Devresi Yüksek"),
    ("P050A", "Soğuk Başlatma Rölanti Kontrol Sistemi Performansı"),
    ("P050B", "Soğuk Başlatma Ateşleme Zamanlaması Performansı"),
    ("P050C", "Soğuk Başlatma Motor Soğutma Sıvısı Sıcaklığı Performansı"),
    ("P050D", "Soğuk Başlatma Düzensiz Rölanti"),
    ("P050E", "Soğuk Başlatma Egzoz Sıcaklığı Çok Düşük"),
    ("P050F", "Fren Desteği Vakumu Çok Düşük"),
    ("P0510", "Kapalı Gaz Kelebeği Konum Şalteri"),
    ("P0511", "Rölanti Hava Kontrol Devresi"),
    ("P0512", "Marş İsteği Devresi"),
    ("P0513", "Yanlış İmmobilizer Anahtarı"),
    ("P0514", "Akü Sıcaklık Sensörü Devresi Aralık/Performans"),
    ("P0515", "Akü Sıcaklık Sensörü Devresi"),
    ("P0516", "Akü Sıcaklık Sensörü Devresi Düşük"),
    ("P0517", "Akü Sıcaklık Sensörü Devresi Yüksek"),
    ("P0518", "Rölanti Hava Kontrol Devresi Aralıklı"),
    ("P0519", "Rölanti Hava Kontrol Sistemi Performansı"),
    ("P051A", "Karter Basınç Sensörü A Devresi"),
    ("P051B", "Karter Basınç Sensörü A Devresi Aralık/Performans"),
    ("P051C", "Karter Basınç Sensörü A Devresi Düşük"),
    ("P051D", "Karter Basınç Sensörü A Devresi Yüksek"),
    ("P051E", "Karter Basınç Sensörü A Devresi Aralıklı/Düzensiz"),
    ("P051F", "PCV Filtresi Kısıtlı"),
    ("P0520", "Motor Yağ Basıncı Sensörü/Şalteri A Devresi"),
    ("P0521", "Motor Yağ Basıncı Sensörü/Şalteri A Aralık/Performans"),
    ("P0522", "Motor Yağ Basıncı Sensörü/Şalteri A Düşük"),
    ("P0523", "Motor Yağ Basıncı Sensörü/Şalteri A Yüksek"),
    ("P0524", "Motor Yağ Basıncı Çok Düşük"),
    ("P0525", "Hız Sabitleyici Servo Kontrol Devresi Aralık/Performans"),
    ("P0526", "Fan Hız Sensörü Devresi"),
    ("P0527", "Fan Hız Sensörü Devresi Aralık/Performans"),
    ("P0528", "Fan Hız Sensörü Devresi Sinyal Yok"),
    ("P0529", "Fan Hız Sensörü Devresi Aralıklı"),
    ("P052A", "Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Aşırı Erken Bank 1"),
    ("P052B", "Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Aşırı Geç Bank 1"),
    ("P052C", "Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Aşırı Erken Bank 2"),
    ("P052D", "Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Aşırı Geç Bank 2"),
    ("P052E", "PCV Düzenleyici Valf Performansı"),
    ("P052F", "Kızdırma Bujisi Kontrol Modülü 1 Sistem Gerilimi"),
    ("P0530", "A/C Soğutucu Akışkan Basınç Sensörü A Devresi"),
    ("P0531", "A/C Soğutucu Akışkan Basınç Sensörü A Devresi Aralık/Performans"),
    ("P0532", "A/C Soğutucu Akışkan Basınç Sensörü A Devresi Düşük"),
    ("P0533", "A/C Soğutucu Akışkan Basınç Sensörü A Devresi Yüksek"),
    ("P0534", "A/C Soğutucu Akışkan Şarj Kaybı"),
    ("P0535", "A/C Evaporatör Sıcaklık Sensörü Devresi"),
    ("P0536", "A/C Evaporatör Sıcaklık Sensörü Devresi Aralık/Performans"),
    ("P0537", "A/C Evaporatör Sıcaklık Sensörü Devresi Düşük"),
    ("P0538", "A/C Evaporatör Sıcaklık Sensörü Devresi Yüksek"),
    ("P0539", "A/C Evaporatör Sıcaklık Sensörü Devresi Aralıklı"),
    ("P053A", "PCV Isıtıcı A Kontrol Devresi/Açık Devre"),
    ("P053B", "PCV Isıtıcı A Kontrol Devresi Düşük"),
    ("P053C", "PCV Isıtıcı A Kontrol Devresi Yüksek"),
    ("P053D", "PCV Isıtıcı A Performansı"),
    ("P053E", "Karter Basıncı Çok Yüksek"),
    ("P053F", "Soğuk Başlatma Yakıt Basıncı Performansı Bank 1"),
    ("P0540", "Emme Havası Isıtıcısı A Devresi"),
    ("P0541", "Emme Havası Isıtıcısı A Devresi Düşük"),
    ("P0542", "Emme Havası Isıtıcısı A Devresi Yüksek"),
    ("P0543", "Emme Havası Isıtıcısı A Devresi Açık"),
    ("P0544", "Egzoz Gazı Sıcaklık Sensörü Devresi Bank 1 Sensör 1"),
    ("P0545", "Egzoz Gazı Sıcaklık Sensörü Devresi Düşük Bank 1 Sensör 1"),
    ("P0546", "Egzoz Gazı Sıcaklık Sensörü Devresi Yüksek Bank 1 Sensör 1"),
    ("P0547", "Egzoz Gazı Sıcaklık Sensörü Devresi Bank 2 Sensör 1"),
    ("P0548", "Egzoz Gazı Sıcaklık Sensörü Devresi Düşük Bank 2 Sensör 1"),
    ("P0549", "Egzoz Gazı Sıcaklık Sensörü Devresi Yüksek Bank 2 Sensör 1"),
    ("P054A", "Soğuk Başlatma B Eksantrik Mili Konum Zamanlaması Aşırı Erken Bank 1"),
    ("P054B", "Soğuk Başlatma B Eksantrik Mili Konum Zamanlaması Aşırı Geç Bank 1"),
    ("P054C", "Soğuk Başlatma B Eksantrik Mili Konum Zamanlaması Aşırı Erken Bank 2"),
    ("P054D", "Soğuk Başlatma B Eksantrik Mili Konum Zamanlaması Aşırı Geç Bank 2"),
    ("P054E", "Rölanti Kontrol Sistemi Yakıt Miktarı Beklenenden Düşük"),
    ("P054F", "Rölanti Kontrol Sistemi Yakıt Miktarı Beklenenden Yüksek"),
    ("P0550", "Hidrolik Direksiyon Basınç Sensörü/Şalteri Devresi"),
    ("P0551", "Hidrolik Direksiyon Basınç Sensörü/Şalteri Devresi Aralık/Performans"),
    ("P0552", "Hidrolik Direksiyon Basınç Sensörü/Şalteri Devresi Düşük"),
    ("P0553", "Hidrolik Direksiyon Basınç Sensörü/Şalteri Devresi Yüksek"),
    ("P0554", "Hidrolik Direksiyon Basınç Sensörü/Şalteri Devresi Aralıklı"),
    ("P0555", "Fren Desteği Basınç Sensörü Devresi"),
    ("P0556", "Fren Desteği Basınç Sensörü Devresi Aralık/Performans"),
    ("P0557", "Fren Desteği Basınç Sensörü Devresi Düşük"),
    ("P0558", "Fren Desteği Basınç Sensörü Devresi Yüksek"),
    ("P0559", "Fren Desteği Basınç Sensörü Devresi Aralıklı"),
    ("P055A", "Motor Yağ Basıncı Sensörü/Şalteri B Devresi"),
    ("P055B", "Motor Yağ Basıncı Sensörü/Şalteri B Aralık/Performans"),
    ("P055C", "Motor Yağ Basıncı Sensörü/Şalteri B Düşük"),
    ("P055D", "Motor Yağ Basıncı Sensörü/Şalteri B Yüksek"),
    ("P055E", "Oksijen Sensörü Kontrol Modülü Sistem Gerilimi"),
    ("P055F", "Motor Yağ Basıncı Aralık Dışında"),
    ("P0560", "Sistem voltajı arızası"),
    ("P0561", "Sistem Gerilimi Kararsız"),
    ("P0562", "Sistem voltajı düşük"),
    ("P0563", "Sistem voltajı yüksek"),
    ("P0564", "Hız Sabitleyici Çok Fonksiyonlu Giriş A Devresi"),
    ("P0565", "Hız Sabitleyici Açma Sinyali"),
    ("P0566", "Hız Sabitleyici Kapatma Sinyali"),
    ("P0567", "Hız Sabitleyici Devam Ettirme Sinyali"),
    ("P0568", "Hız Sabitleyici Ayarlama Sinyali"),
    ("P0569", "Hız Sabitleyici Yavaşlama (Coast) Sinyali"),
    ("P056A", "Hız Sabitleyici Mesafe Artırma Sinyali"),
    ("P056B", "Hız Sabitleyici Mesafe Azaltma Sinyali"),
    ("P056C", "Hız Sabitleyici İptal Sinyali"),
    ("P056D", "Redüktan (AdBlue) Kontrol Modülü Sistem Gerilimi"),
    ("P056E", "Soğuk Başlatma Turbo/Süperşarj Basınç Kontrolü A Performansı"),
    ("P056F", "Soğuk Başlatma Turbo/Süperşarj Basınç Kontrolü B Performansı"),
    ("P0570", "Hız Sabitleyici Hızlanma Sinyali"),
    ("P0571", "Fren müşiri A devresi arızası"),
    ("P0572", "Fren Şalteri A Devresi Düşük"),
    ("P0573", "Fren Şalteri A Devresi Yüksek"),
    ("P0574", "Hız Sabitleyici Sistemi Araç Hızı Çok Yüksek"),
    ("P0575", "Hız Sabitleyici Giriş Devresi"),
    ("P0576", "Hız Sabitleyici Giriş Devresi Düşük"),
    ("P0577", "Hız Sabitleyici Giriş Devresi Yüksek"),
    ("P0578", "Hız Sabitleyici Çok Fonksiyonlu Giriş A Devresi Takılı Kaldı"),
    ("P0579", "Hız Sabitleyici Çok Fonksiyonlu Giriş A Devresi Aralık/Performans"),
    ("P057A", "Fren Pedalı Konum Sensörü A Devresi/Açık Devre"),
    ("P057B", "Fren Pedalı Konum Sensörü A Devresi Aralık/Performans"),
    ("P057C", "Fren Pedalı Konum Sensörü A Devresi Düşük"),
    ("P057D", "Fren Pedalı Konum Sensörü A Devresi Yüksek"),
    ("P057E", "Fren Pedalı Konum Sensörü A Devresi Aralıklı/Düzensiz"),
    ("P057F", "Akü A Şarj Durumu Performansı"),
    ("P0580", "Hız Sabitleyici Çok Fonksiyonlu Giriş A Devresi Düşük"),
    ("P0581", "Hız Sabitleyici Çok Fonksiyonlu Giriş A Devresi Yüksek"),
    ("P0582", "Hız Sabitleyici Vakum Kontrol Devresi/Açık Devre"),
    ("P0583", "Hız Sabitleyici Vakum Kontrol Devresi Düşük"),
    ("P0584", "Hız Sabitleyici Vakum Kontrol Devresi Yüksek"),
    ("P0585", "Hız Sabitleyici Çok Fonksiyonlu Giriş A/B Korelasyonu"),
    ("P0586", "Hız Sabitleyici Havalandırma Kontrol Devresi/Açık Devre"),
    ("P0587", "Hız Sabitleyici Havalandırma Kontrol Devresi Düşük"),
    ("P0588", "Hız Sabitleyici Havalandırma Kontrol Devresi Yüksek"),
    ("P0589", "Hız Sabitleyici Çok Fonksiyonlu Giriş B Devresi"),
    ("P058A", "Akü İzleme Modülü Performansı"),
    ("P058B", "Akü İzleme Modülü Akım İzleme Performansı"),
    ("P058C", "Akü İzleme Modülü Sıcaklık İzleme Performansı"),
    ("P058D", "Akü İzleme Modülü Gerilim İzleme Performansı"),
    ("P058E", "Akü İzleme Modülü Sıcaklığı Çok Yüksek"),
    ("P058F", "Akü İzleme Modülü Sıcaklığı Çok Düşük"),
    ("P0590", "Hız Sabitleyici Çok Fonksiyonlu Giriş B Devresi Takılı Kaldı"),
    ("P0591", "Hız Sabitleyici Çok Fonksiyonlu Giriş B Devresi Aralık/Performans"),
    ("P0592", "Hız Sabitleyici Çok Fonksiyonlu Giriş B Devresi Düşük"),
    ("P0593", "Hız Sabitleyici Çok Fonksiyonlu Giriş B Devresi Yüksek"),
    ("P0594", "Hız Sabitleyici Servo Kontrol Devresi/Açık Devre"),
    ("P0595", "Hız Sabitleyici Servo Kontrol Devresi Düşük"),
    ("P0596", "Hız Sabitleyici Servo Kontrol Devresi Yüksek"),
    ("P0597", "Termostat Isıtıcı Kontrol Devresi/Açık Devre"),
    ("P0598", "Termostat Isıtıcı Kontrol Devresi Düşük"),
    ("P0599", "Termostat Isıtıcı Kontrol Devresi Yüksek"),
    ("P059A", "Aktif Izgara Hava Panjuru A Konum Sensörü Devresi"),
    ("P059B", "Aktif Izgara Hava Panjuru A Konum Sensörü Devresi Aralık/Performans"),
    ("P059C", "Aktif Izgara Hava Panjuru A Konum Sensörü Devresi Yüksek"),
    ("P059D", "Aktif Izgara Hava Panjuru A Konum Sensörü Devresi Düşük"),
    ("P059E", "Aktif Izgara Hava Panjuru A Konum Sensörü Devresi Aralıklı"),
    ("P059F", "Aktif Izgara Hava Panjuru A Performansı/Kapalı Takılı Kaldı"),
    ("P05A0", "Aktif Izgara Hava Panjuru A Açık Takılı Kaldı"),
    ("P05A1", "Aktif Izgara Hava Panjuru A Konum Sensörü Min/Maks Durma Noktası Performansı"),
    ("P05A2", "Aktif Izgara Hava Panjuru A Kontrol Devresi/Açık Devre"),
    ("P05A3", "Aktif Izgara Hava Panjuru A Kontrol Devresi Aralık/Performans"),
    ("P05A4", "Aktif Izgara Hava Panjuru A Kontrol Devresi Yüksek"),
    ("P05A5", "Aktif Izgara Hava Panjuru A Kontrol Devresi Düşük"),
    ("P05A6", "Aktif Izgara Hava Panjuru A Besleme Gerilimi Devresi/Açık Devre"),
    ("P05A7", "Aktif Izgara Hava Panjuru A Besleme Gerilimi Devresi Düşük"),
    ("P05A8", "Aktif Izgara Hava Panjuru A Besleme Gerilimi Devresi Yüksek"),
    ("P05A9", "Aktif Izgara Hava Panjuru B Konum Sensörü Devresi"),
    ("P05AA", "Aktif Izgara Hava Panjuru B Konum Sensörü Devresi Aralık/Performans"),
    ("P05AB", "Aktif Izgara Hava Panjuru B Konum Sensörü Devresi Yüksek"),
    ("P05AC", "Aktif Izgara Hava Panjuru B Konum Sensörü Devresi Düşük"),
    ("P05AD", "Aktif Izgara Hava Panjuru B Konum Sensörü Devresi Aralıklı"),
    ("P05AE", "Aktif Izgara Hava Panjuru B Performansı/Kapalı Takılı Kaldı"),
    ("P05AF", "Aktif Izgara Hava Panjuru B Açık Takılı Kaldı"),
    ("P05B0", "Aktif Izgara Hava Panjuru B Konum Sensörü Min/Maks Durma Noktası Performansı"),
    ("P05B1", "Aktif Izgara Hava Panjuru B Kontrol Devresi/Açık Devre"),
    ("P05B2", "Aktif Izgara Hava Panjuru B Kontrol Devresi Aralık/Performans"),
    ("P05B3", "Aktif Izgara Hava Panjuru B Kontrol Devresi Yüksek"),
    ("P05B4", "Aktif Izgara Hava Panjuru B Kontrol Devresi Düşük"),
    ("P05B5", "Aktif Izgara Hava Panjuru B Besleme Gerilimi Devresi/Açık Devre"),
    ("P05B6", "Aktif Izgara Hava Panjuru B Besleme Gerilimi Devresi Düşük"),
    ("P05B7", "Aktif Izgara Hava Panjuru B Besleme Gerilimi Devresi Yüksek"),
    ("P05B8", "Kısıtlama Sistemi Açılma Sinyali Devresi/Açık Devre"),
    ("P05B9", "Kısıtlama Sistemi Açılma Sinyali Devresi Düşük"),
    ("P05BA", "Kısıtlama Sistemi Açılma Sinyali Devresi Yüksek"),
    ("P05BB", "Kısıtlama Sistemi Açıldı"),
    ("P05BC", "Start-Stop Modu Şalteri Devresi/Açık Devre"),
    ("P05BD", "Start-Stop Modu Şalteri Devresi Aralık/Performans"),
    ("P05BE", "Start-Stop Modu Şalteri Devresi Düşük"),
    ("P05BF", "Start-Stop Modu Şalteri Devresi Yüksek"),
    ("P05C0", "Aktif Izgara Hava Panjuru Modülü A Aşırı Sıcaklık"),
    ("P05C1", "Aktif Izgara Hava Panjuru Modülü B Aşırı Sıcaklık"),
    ("P05C2", "Motor Soğutma Sıvısı Basınç Sensörü Devresi"),
    ("P05C3", "Motor Soğutma Sıvısı Basınç Sensörü Devresi Aralık/Performans"),
    ("P05C4", "Motor Soğutma Sıvısı Basınç Sensörü Devresi Düşük"),
    ("P05C5", "Motor Soğutma Sıvısı Basınç Sensörü Devresi Yüksek"),
    ("P05C6", "Motor Soğutma Sıvısı Basınç Sensörü Devresi Aralıklı/Düzensiz"),
    ("P05C7", "Ekonomi Modu Şalteri Devresi/Açık Devre"),
    ("P05C8", "Ekonomi Modu Şalteri Devresi Aralık/Performans"),
    ("P05C9", "Ekonomi Modu Şalteri Devresi Düşük"),
    ("P05CA", "Ekonomi Modu Şalteri Devresi Yüksek"),
    ("P05CB", "Araç Donanımı Uyumsuzluğu"),
    ("P05CC", "Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Performansı Bank 1"),
    ("P05CD", "Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Performansı Bank 2"),
    ("P05CE", "Soğuk Başlatma B Eksantrik Mili Konum Zamanlaması Performansı Bank 1"),
    ("P05CF", "Soğuk Başlatma B Eksantrik Mili Konum Zamanlaması Performansı Bank 2"),
    ("P05D0", "Sürüş Modu Seçme Şalteri A Devresi"),
    ("P05D1", "Sürüş Modu Seçme Şalteri A Devresi Düşük"),
    ("P05D2", "Sürüş Modu Seçme Şalteri A Devresi Yüksek"),
    ("P05D3", "Sürüş Modu Seçme Şalteri A Aralık/Performans"),
    ("P05D4", "Sürüş Modu Seçme Şalteri B Devresi"),
    ("P05D5", "Sürüş Modu Seçme Şalteri B Devresi Düşük"),
    ("P05D6", "Sürüş Modu Seçme Şalteri B Devresi Yüksek"),
    ("P05D7", "Sürüş Modu Seçme Şalteri B Aralık/Performans"),
    ("P05D8", "PCV Düzenleyici Valf Kontrol Devresi/Açık Devre"),
    ("P05D9", "PCV Düzenleyici Valf Kontrol Devresi Düşük"),
    ("P05DA", "PCV Düzenleyici Valf Kontrol Devresi Yüksek"),
    ("P05DB", "Fren Pedalı Konum Sensörü B Devresi/Açık Devre"),
    ("P05DC", "Fren Pedalı Konum Sensörü B Devresi Aralık/Performans"),
    ("P05DD", "Fren Pedalı Konum Sensörü B Devresi Düşük"),
    ("P05DE", "Fren Pedalı Konum Sensörü B Devresi Yüksek"),
    ("P05DF", "Fren Pedalı Konum Sensörü B Devresi Aralıklı/Düzensiz"),
    ("P05E0", "Fren Pedalı Konum Sensörü A/B Korelasyonu"),
    ("P05E1", "A/C Soğutucu Akışkan Basınç Sensörü A Devresi Aralıklı/Düzensiz"),
    ("P05E2", "A/C Soğutucu Akışkan Basınç Sensörü B Devresi Aralıklı/Düzensiz"),
    ("P05E3", "Park Freni Sensörü/Şalteri Devresi"),
    ("P05E4", "Park Freni Sensörü/Şalteri Devresi Düşük"),
    ("P05E5", "Park Freni Sensörü/Şalteri Devresi Yüksek"),
    ("P05E6", "Park Freni Sensörü/Şalteri Devresi Aralık/Performans"),
    ("P05E7", "Park Freni Sensörü/Şalteri Devresi Aralıklı/Düzensiz"),
    ("P05E8", "Motor Yağı Baypas Valfi Kontrol Devresi/Açık Devre"),
    ("P05E9", "Motor Yağı Baypas Valfi Kontrol Devresi Düşük"),
    ("P05EA", "Motor Yağı Baypas Valfi Kontrol Devresi Yüksek"),
    ("P05EB", "Soğuk Başlatma SCR NOx Katalizör Giriş Sıcaklığı Çok Düşük"),
    ("P05EC", "Soğuk Başlatma Enjeksiyon Zamanlaması Performansı"),
    ("P05ED", "Redüktan Isıtıcı Kontrol Modülü Besleme Gerilimi"),
    ("P05EE", "Redüktan Pompa Besleme Gerilimi Devresi/Açık Devre"),
    ("P05EF", "Redüktan Pompa Besleme Gerilimi Devresi Düşük"),
    ("P05F0", "Redüktan Pompa Besleme Gerilimi Devresi Yüksek"),
    ("P05F1", "Redüktan Pompa Besleme Gerilimi Devresi Açık Takılı Kaldı"),
    ("P05F2", "Redüktan Pompa Besleme Gerilimi Devresi Kapalı Takılı Kaldı"),
    ("P05F3", "Egzoz Son İşlem Güç Rölesi Kontrol Devresi/Açık Devre"),
    ("P05F4", "Egzoz Son İşlem Güç Rölesi Kontrol Devresi Düşük"),
    ("P05F5", "Egzoz Son İşlem Güç Rölesi Kontrol Devresi Yüksek"),
    ("P05F6", "Egzoz Son İşlem Güç Rölesi Kontrol Devresi Açık Takılı Kaldı"),
    ("P05F7", "Egzoz Son İşlem Güç Rölesi Kontrol Devresi Kapalı Takılı Kaldı"),
    ("P05F8", "Redüktan Isıtıcı Kontrol Modülü Performansı"),
    ("P05F9", "Start-Stop Durum Sinyali Devresi"),
    ("P05FA", "Start-Stop Durum Sinyali Devresi Düşük"),
    ("P05FB", "Start-Stop Durum Sinyali Devresi Yüksek"),
    ("P05FC", "Soğuk Başlatma Yakıt Basıncı Performansı Bank 2"),
    ("P05FD", "Turbo/Süperşarj Basınç Kontrolü A Sıcaklığı Çok Yüksek"),
    ("P05FE", "Aktif Izgara Hava Panjuru C Performansı/Kapalı Takılı Kaldı"),
    ("P05FF", "Fren Basıncı Sensörü/Fren Pedalı Konum Sensörü Korelasyonu"),
    ("P0600", "Seri iletişim hattı arızası"),
    ("P0601", "İç kontrol modülü bellek sağlama toplamı hatası"),
    ("P0602", "Kontrol Modülü Programlama Hatası"),
    ("P0603", "İç kontrol modülü KAM (keep alive memory) hatası"),
    ("P0604", "İç kontrol modülü RAM hatası"),
    ("P0605", "Kontrol Modülü Dahili Salt Okunur Bellek (ROM) Hatası"),
    ("P0606", "ECM/PCM işlemci arızası"),
    ("P0607", "Kontrol Modülü Performansı"),
    ("P0608", "Kontrol Modülü Hız Sinyali Çıkışı A"),
    ("P0609", "Kontrol Modülü Hız Sinyali Çıkışı B"),
    ("P060A", "Kontrol Modülü Dahili İzleme İşlemcisi Performansı"),
    ("P060B", "Kontrol Modülü Dahili A/D Dönüştürme Performansı"),
    ("P060C", "Kontrol Modülü Dahili Ana İşlemci Performansı"),
    ("P060D", "Kontrol Modülü Dahili Gaz Pedalı Konumu Performansı"),
    ("P060E", "Kontrol Modülü Dahili Gaz Kelebeği Konumu Performansı"),
    ("P060F", "Kontrol Modülü Dahili Soğutma Sıvısı Sıcaklığı Performansı"),
    ("P0610", "Kontrol Modülü Araç Donanım Seçenekleri Hatası"),
    ("P0611", "Yakıt Enjektörü Kontrol Modülü Performansı"),
    ("P0612", "Yakıt Enjektörü Kontrol Modülü Röle Kontrolü"),
    ("P0613", "Şanzıman Kontrol Modülü (TCM) İşlemcisi"),
    ("P0614", "Motor Kontrol Modülü/Şanzıman Kontrol Modülü Uyumsuz"),
    ("P0615", "Marş Rölesi A Devresi"),
    ("P0616", "Marş Rölesi A Devresi Düşük"),
    ("P0617", "Marş Rölesi A Devresi Yüksek"),
    ("P0618", "Alternatif Yakıt Kontrol Modülü KAM Hatası"),
    ("P0619", "Alternatif Yakıt Kontrol Modülü RAM/ROM Hatası"),
    ("P061A", "Kontrol Modülü Dahili Tork Performansı"),
    ("P061B", "Kontrol Modülü Dahili Tork Hesaplama Performansı"),
    ("P061C", "Kontrol Modülü Dahili Motor Devri Performansı"),
    ("P061D", "Kontrol Modülü Dahili Motor Hava Kütlesi Performansı"),
    ("P061E", "Kontrol Modülü Dahili Fren Sinyali Performansı"),
    ("P061F", "Kontrol Modülü Dahili Gaz Kelebeği Aktüatör Kontrolcüsü Performansı"),
    ("P0620", "Şarj alternatörü kontrol devresi arızası"),
    ("P0621", "Şarj Lambası/L Terminali Devresi"),
    ("P0622", "Alternatör Alan/Klemens F Devresi"),
    ("P0623", "Alternatör Şarj Gösterge Lambası Kontrol Devresi"),
    ("P0624", "Yakıt Deposu Kapağı Uyarı Lambası Kontrol Devresi"),
    ("P0625", "Şarj alternatörü alan terminali devre düşük"),
    ("P0626", "Alternatör Alan/Klemens F Devresi Yüksek"),
    ("P0627", "Yakıt Pompası A Kontrol Devresi/Açık Devre"),
    ("P0628", "Yakıt Pompası A Kontrol Devresi Düşük"),
    ("P0629", "Yakıt Pompası A Kontrol Devresi Yüksek"),
    ("P062A", "Yakıt Pompası A Kontrol Devresi Aralık/Performans"),
    ("P062B", "Kontrol Modülü Dahili Yakıt Enjektörü Kontrol Performansı"),
    ("P062C", "Kontrol Modülü Dahili Araç Hızı Performansı"),
    ("P062D", "Yakıt Enjektörü Sürücü Devresi Performansı Bank 1"),
    ("P062E", "Yakıt Enjektörü Sürücü Devresi Performansı Bank 2"),
    ("P062F", "Kontrol Modülü Dahili EEPROM Hatası"),
    ("P0630", "VIN Programlanmamış veya ECM/PCM ile Uyumsuz"),
    ("P0631", "VIN Programlanmamış veya Şanzıman Kontrol Modülü Uyumsuz"),
    ("P0632", "Kilometre Sayacı Programlanmamış Motor/Şanzıman Kontrol Modülü"),
    ("P0633", "İmmobilizer Anahtarı Programlanmamış Motor/Şanzıman Kontrol Modülü"),
    ("P0634", "Kontrol Modülü Dahili Sıcaklığı A Çok Yüksek"),
    ("P0635", "Hidrolik Direksiyon Kontrol Devresi"),
    ("P0636", "Hidrolik Direksiyon Kontrol Devresi Düşük"),
    ("P0637", "Hidrolik Direksiyon Kontrol Devresi Yüksek"),
    ("P0638", "Gaz Kelebeği Aktüatörü Kontrol Aralığı/Performansı Bank 1"),
    ("P0639", "Gaz Kelebeği Aktüatörü Kontrol Aralığı/Performansı Bank 2"),
    ("P063A", "Alternatör Gerilim Algılama Devresi A"),
    ("P063B", "Alternatör Gerilim Algılama Devresi A Aralık/Performans"),
    ("P063C", "Alternatör Gerilim Algılama Devresi A Düşük"),
    ("P063D", "Alternatör Gerilim Algılama Devresi A Yüksek"),
    ("P063E", "Otomatik Yapılandırma Gaz Kelebeği Girişi Yok Bank 1"),
    ("P063F", "Otomatik Yapılandırma Motor Soğutma Sıvısı Sıcaklığı Girişi Yok"),
    ("P0640", "Emme Havası Isıtıcı Kontrol Devresi"),
    ("P0641", "Sensör Referans Gerilimi A Devresi/Açık Devre"),
    ("P0642", "Sensör Referans Gerilimi A Devresi Düşük"),
    ("P0643", "Sensör Referans Gerilimi A Devresi Yüksek"),
    ("P0644", "Sürücü Ekranı Seri İletişim Devresi"),
    ("P0645", "A/C Kompresör Debriyajı Röle Kontrol Devresi"),
    ("P0646", "A/C Kompresör Debriyajı Röle Kontrol Devresi Düşük"),
    ("P0647", "A/C Kompresör Debriyajı Röle Kontrol Devresi Yüksek"),
    ("P0648", "İmmobilizer Lambası Kontrol Devresi"),
    ("P0649", "Hız Kontrolü (Tempomat) Lambası Kontrol Devresi"),
    ("P064A", "Yakıt Pompası Kontrol Modülü A"),
    ("P064B", "Güç Çıkışı (PTO) Kontrol Modülü"),
    ("P064C", "Kızdırma Bujisi Kontrol Modülü 1"),
    ("P064D", "Kontrol Modülü Dahili O2 Sensörü İşlemcisi Performansı Bank 1"),
    ("P064E", "Kontrol Modülü Dahili O2 Sensörü İşlemcisi Performansı Bank 2"),
    ("P064F", "Yetkisiz Yazılım/Kalibrasyon Algılandı"),
    ("P0650", "MIL (Arıza Lambası) Kontrol Devresi/Açık Devre"),
    ("P0651", "Sensör Referans Gerilimi B Devresi/Açık Devre"),
    ("P0652", "Sensör Referans Gerilimi B Devresi Düşük"),
    ("P0653", "Sensör Referans Gerilimi B Devresi Yüksek"),
    ("P0654", "Motor Devri Çıkış Devresi/Açık Devre"),
    ("P0655", "Motor Aşırı Sıcaklık Lambası Çıkış Kontrol Devresi"),
    ("P0656", "Yakıt Seviyesi Çıkış Devresi"),
    ("P0657", "Aktüatör Besleme Gerilimi A Devresi/Açık Devre"),
    ("P0658", "Aktüatör Besleme Gerilimi A Devresi Düşük"),
    ("P0659", "Aktüatör Besleme Gerilimi A Devresi Yüksek"),
    ("P065A", "Alternatör Sistemi Performansı"),
    ("P065B", "Alternatör A Kontrol Devresi Aralık/Performans"),
    ("P065C", "Alternatör A Mekanik Performansı"),
    ("P065D", "Redüktan Sistemi Arıza Lambası Kontrol Devresi"),
    ("P065E", "Emme Manifoldu Ayar Valfi Performansı Bank 1"),
    ("P065F", "Emme Manifoldu Ayar Valfi Performansı Bank 2"),
    ("P0660", "Emme Manifoldu Ayar Valfi Kontrol Devresi/Açık Devre Bank 1"),
    ("P0661", "Emme Manifoldu Ayar Valfi Kontrol Devresi Düşük Bank 1"),
    ("P0662", "Emme Manifoldu Ayar Valfi Kontrol Devresi Yüksek Bank 1"),
    ("P0663", "Emme Manifoldu Ayar Valfi Kontrol Devresi/Açık Devre Bank 2"),
    ("P0664", "Emme Manifoldu Ayar Valfi Kontrol Devresi Düşük Bank 2"),
    ("P0665", "Emme Manifoldu Ayar Valfi Kontrol Devresi Yüksek Bank 2"),
    ("P0666", "Kontrol Modülü Dahili Sıcaklık Sensörü A Devresi"),
    ("P0667", "Kontrol Modülü Dahili Sıcaklık Sensörü A Aralık/Performans"),
    ("P0668", "Kontrol Modülü Dahili Sıcaklık Sensörü A Devresi Düşük"),
    ("P0669", "Kontrol Modülü Dahili Sıcaklık Sensörü A Devresi Yüksek"),
    ("P066A", "Silindir 1 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P066B", "Silindir 1 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P066C", "Silindir 2 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P066D", "Silindir 2 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P066E", "Silindir 3 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P066F", "Silindir 3 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P0670", "Kızdırma Bujisi Kontrol Modülü 1 Kontrol Devresi/Açık Devre"),
    ("P0671", "Silindir 1 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0672", "Silindir 2 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0673", "Silindir 3 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0674", "Silindir 4 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0675", "Silindir 5 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0676", "Silindir 6 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0677", "Silindir 7 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0678", "Silindir 8 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0679", "Silindir 9 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P067A", "Silindir 4 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P067B", "Silindir 4 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P067C", "Silindir 5 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P067D", "Silindir 5 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P067E", "Silindir 6 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P067F", "Silindir 6 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P0680", "Silindir 10 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0681", "Silindir 11 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0682", "Silindir 12 Kızdırma Bujisi Devresi/Açık Devre"),
    ("P0683", "Kızdırma Bujisi Kontrol Modülü 1 - Motor Kontrol Modülü İletişim Devresi"),
    ("P0684", "Kızdırma Bujisi Kontrol Modülü 1 - Motor Kontrol Modülü İletişim Devresi Aralık/Performans"),
    ("P0685", "ECM/PCM Güç Rölesi Kontrol Devresi/Açık Devre"),
    ("P0686", "ECM/PCM Güç Rölesi Kontrol Devresi Düşük"),
    ("P0687", "ECM/PCM Güç Rölesi Kontrol Devresi Yüksek"),
    ("P0688", "Motor Kontrol Modülü Güç Rölesi Algılama Devresi/Açık Devre"),
    ("P0689", "Motor Kontrol Modülü Güç Rölesi Algılama Devresi Düşük"),
    ("P068A", "Motor Kontrol Modülü Güç Rölesi Enerjisiz Kalma Performansı Çok Erken"),
    ("P068B", "Motor Kontrol Modülü Güç Rölesi Enerjisiz Kalma Performansı Çok Geç"),
    ("P068C", "Silindir 7 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P068D", "Silindir 7 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P068E", "Silindir 8 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P068F", "Silindir 8 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P0690", "Motor Kontrol Modülü Güç Rölesi Algılama Devresi Yüksek"),
    ("P0691", "Fan 1 Kontrol Devresi Düşük"),
    ("P0692", "Fan 1 Kontrol Devresi Yüksek"),
    ("P0693", "Fan 2 Kontrol Devresi Düşük"),
    ("P0694", "Fan 2 Kontrol Devresi Yüksek"),
    ("P0695", "Fan 3 Kontrol Devresi Düşük"),
    ("P0696", "Fan 3 Kontrol Devresi Yüksek"),
    ("P0697", "Sensör Referans Gerilimi C Devresi/Açık Devre"),
    ("P0698", "Sensör Referans Gerilimi C Devresi Düşük"),
    ("P0699", "Sensör Referans Gerilimi C Devresi Yüksek"),
    ("P069A", "Silindir 9 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P069B", "Silindir 9 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P069C", "Silindir 10 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P069D", "Silindir 10 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P069E", "Yakıt Pompası Kontrol Modülü Motor Arıza Lambası Yakmayı Talep Ediyor"),
    ("P069F", "Gaz Kelebeği Aktüatörü Kontrol Lambası Kontrol Devresi"),
    ("P06A0", "Değişken A/C Kompresörü Kontrol Devresi"),
    ("P06A1", "Değişken A/C Kompresörü Kontrol Devresi Düşük"),
    ("P06A2", "Değişken A/C Kompresörü Kontrol Devresi Yüksek"),
    ("P06A3", "Sensör Referans Gerilimi D Devresi/Açık Devre"),
    ("P06A4", "Sensör Referans Gerilimi D Devresi Düşük"),
    ("P06A5", "Sensör Referans Gerilimi D Devresi Yüksek"),
    ("P06A6", "Sensör Referans Gerilimi A Devresi Aralık/Performans"),
    ("P06A7", "Sensör Referans Gerilimi B Devresi Aralık/Performans"),
    ("P06A8", "Sensör Referans Gerilimi C Devresi Aralık/Performans"),
    ("P06A9", "Sensör Referans Gerilimi D Devresi Aralık/Performans"),
    ("P06AA", "Kontrol Modülü Dahili Sıcaklığı B Çok Yüksek"),
    ("P06AB", "Kontrol Modülü Dahili Sıcaklık Sensörü B Devresi"),
    ("P06AC", "Kontrol Modülü Dahili Sıcaklık Sensörü B Aralık/Performans"),
    ("P06AD", "Kontrol Modülü Dahili Sıcaklık Sensörü B Devresi Düşük"),
    ("P06AE", "Kontrol Modülü Dahili Sıcaklık Sensörü B Devresi Yüksek"),
    ("P06AF", "Tork Yönetim Sistemi Zorunlu Motor Kapatma"),
    ("P06B0", "Sensör Güç Beslemesi A Devresi/Açık Devre"),
    ("P06B1", "Sensör Güç Beslemesi A Devresi Düşük"),
    ("P06B2", "Sensör Güç Beslemesi A Devresi Yüksek"),
    ("P06B3", "Sensör Güç Beslemesi B Devresi/Açık Devre"),
    ("P06B4", "Sensör Güç Beslemesi B Devresi Düşük"),
    ("P06B5", "Sensör Güç Beslemesi B Devresi Yüksek"),
    ("P06B6", "Kontrol Modülü Dahili Vuruntu/Yanma Titreşim Sensörü İşlemcisi 1 Performansı"),
    ("P06B7", "Kontrol Modülü Dahili Vuruntu/Yanma Titreşim Sensörü İşlemcisi 2 Performansı"),
    ("P06B8", "Kontrol Modülü Dahili Uçucu Olmayan Rastgele Erişim Belleği (NVRAM) Hatası"),
    ("P06B9", "Silindir 1 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06BA", "Silindir 2 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06BB", "Silindir 3 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06BC", "Silindir 4 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06BD", "Silindir 5 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06BE", "Silindir 6 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06BF", "Silindir 7 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06C0", "Silindir 8 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06C1", "Silindir 9 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06C2", "Silindir 10 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06C3", "Silindir 11 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06C4", "Silindir 12 Kızdırma Bujisi Devresi Aralık/Performans"),
    ("P06C5", "Silindir 1 Kızdırma Bujisi Hatalı"),
    ("P06C6", "Silindir 2 Kızdırma Bujisi Hatalı"),
    ("P06C7", "Silindir 3 Kızdırma Bujisi Hatalı"),
    ("P06C8", "Silindir 4 Kızdırma Bujisi Hatalı"),
    ("P06C9", "Silindir 5 Kızdırma Bujisi Hatalı"),
    ("P06CA", "Silindir 6 Kızdırma Bujisi Hatalı"),
    ("P06CB", "Silindir 7 Kızdırma Bujisi Hatalı"),
    ("P06CC", "Silindir 8 Kızdırma Bujisi Hatalı"),
    ("P06CD", "Silindir 9 Kızdırma Bujisi Hatalı"),
    ("P06CE", "Silindir 10 Kızdırma Bujisi Hatalı"),
    ("P06CF", "Silindir 11 Kızdırma Bujisi Hatalı"),
    ("P06D0", "Silindir 12 Kızdırma Bujisi Hatalı"),
    ("P06D1", "Kontrol Modülü Dahili Ateşleme Bobini Kontrol Performansı"),
    ("P06D2", "Sensör Referans Gerilimi E Devresi/Açık Devre"),
    ("P06D3", "Sensör Referans Gerilimi E Devresi Düşük"),
    ("P06D4", "Sensör Referans Gerilimi E Devresi Yüksek"),
    ("P06D5", "Sensör Referans Gerilimi E Devresi Aralık/Performans"),
    ("P06D6", "Sensör Referans Gerilimi F Devresi/Açık Devre"),
    ("P06D7", "Sensör Referans Gerilimi F Devresi Düşük"),
    ("P06D8", "Sensör Referans Gerilimi F Devresi Yüksek"),
    ("P06D9", "Sensör Referans Gerilimi F Devresi Aralık/Performans"),
    ("P06DA", "Motor Yağ Basıncı Kontrol Devresi/Açık Devre"),
    ("P06DB", "Motor Yağ Basıncı Kontrol Devresi Düşük"),
    ("P06DC", "Motor Yağ Basıncı Kontrol Devresi Yüksek"),
    ("P06DD", "Motor Yağ Basıncı Kontrol Devresi Performans/Sürekli Kapalı"),
    ("P06DE", "Motor Yağ Basıncı Kontrol Devresi Sürekli Açık"),
    ("P06DF", "Kızdırma Bujisi Kontrol Modülü 1 Bellek Sağlama Toplamı Hatası"),
    ("P06E0", "Silindir 11 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P06E1", "Silindir 11 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P06E2", "Silindir 12 Kızdırma Bujisi Kontrol Devresi Düşük"),
    ("P06E3", "Silindir 12 Kızdırma Bujisi Kontrol Devresi Yüksek"),
    ("P06E4", "Kontrol Modülü Uyandırma Devresi Performansı"),
    ("P06E5", "Kızdırma Bujisi Kontrol Modülü 1 Performansı"),
    ("P06E6", "Sensör Güç Beslemesi C Devresi/Açık Devre"),
    ("P06E7", "Sensör Güç Beslemesi C Devresi Düşük"),
    ("P06E8", "Sensör Güç Beslemesi C Devresi Yüksek"),
    ("P06E9", "Motor Marş Performansı"),
    ("P06EA", "NOx Sensörü İşlemci Performansı Bank 1 Sensör 1"),
    ("P06EB", "NOx Sensörü İşlemci Performansı Bank 1 Sensör 2"),
    ("P06EC", "Yakıt Enjektörü Kontrol Modülü Tarafından İstenen Arıza Lambası Yakma"),
    ("P06ED", "Motor Devri Çıkış Devresi Düşük"),
    ("P06EE", "Motor Devri Çıkış Devresi Yüksek"),
    ("P06EF", "Motor Yeniden Başlatma Performansı"),
    ("P06F0", "İndirgeyici Kontrol Modülü Dahili Sıcaklık Sensörü Devresi"),
    ("P06F1", "İndirgeyici Kontrol Modülü Dahili Sıcaklık Sensörü Aralık/Performans"),
    ("P06F2", "İndirgeyici Kontrol Modülü Dahili Sıcaklık Sensörü Devresi Düşük"),
    ("P06F3", "İndirgeyici Kontrol Modülü Dahili Sıcaklık Sensörü Devresi Yüksek"),
    ("P06F4", "Durdur-Başlat Modu Lamba Kontrol Devresi"),
    ("P06F5", "Kızdırma Bujisi Kontrol Modülü 2"),
    ("P06F6", "Kızdırma Bujisi Kontrol Modülü 2 Kontrol Devresi/Açık Devre"),
    ("P06F7", "Kızdırma Bujisi Kontrol Modülü 2 Kontrol Devresi Düşük"),
    ("P06F8", "Kızdırma Bujisi Kontrol Modülü 2 Kontrol Devresi Yüksek"),
    ("P06F9", "Kızdırma Bujisi Kontrol Modülü 2 Sistem Gerilimi"),
    ("P06FA", "Kızdırma Bujisi Kontrol Modülü 2 Performansı"),
    ("P06FB", "Kızdırma Bujisi Kontrol Modülü 2 Bellek Sağlama Toplamı Hatası"),
    ("P06FC", "Kızdırma Bujisi Kontrol Modülü 2 - PCM İletişim Devresi"),
    ("P06FD", "Kızdırma Bujisi Kontrol Modülü 2 - PCM İletişim Devresi Aralık/Performans"),
    ("P06FE", "Soğuk Marş Dizel Emme Hava Akışı Kontrol Performansı"),
    ("P06FF", "Ekonomi Modu Lamba Kontrol Devresi"),
    ("P0700", "Şanzıman kontrol sistemi arızası (MIL isteği)"),
    ("P0705", "Şanzıman konum sensörü devresi arızası"),
    ("P0706", "Şanzıman Menzil Sensörü A Devresi Aralık/Performans"),
    ("P0707", "Şanzıman Menzil Sensörü A Devresi Düşük"),
    ("P0710", "Şanzıman Yağ Sıcaklık Sensörü A Devresi"),
    ("P0711", "Şanzıman Yağ Sıcaklık Sensörü A Devresi Aralık/Performans"),
    ("P0712", "Şanzıman Yağ Sıcaklık Sensörü A Devresi Düşük"),
    ("P0713", "Şanzıman Yağ Sıcaklık Sensörü A Devresi Yüksek"),
    ("P0715", "Giriş/türbin hız sensörü A devresi arızası"),
    ("P0717", "Giriş/Türbin Mili Hız Sensörü A Devresi Sinyal Yok"),
    ("P0720", "Çıkış hız sensörü devre arızası"),
    ("P0722", "Çıkış Mili Hız Sensörü Devresi Sinyal Yok"),
    ("P0730", "Hatalı Vites Oranı"),
    ("P0740", "Tork konvertör kavraması devre arızası"),
    ("P0741", "Tork konvertör kavraması performans sorunu veya takılı kaldı"),
    ("P0742", "Tork Konvertörü Kavraması Devresi Sürekli Devrede Kalmış"),
    ("P0750", "Vites solenoid A arızası"),
    ("P0751", "Vites Solenoidi A Performans/Sürekli Devre Dışı Kalmış"),
    ("P0752", "Vites Solenoidi A Sürekli Devrede Kalmış"),
    ("P0755", "Vites solenoid B arızası"),
    ("P0760", "Vites solenoid C arızası"),
    ("P0780", "Vites Değiştirme Hatası"),
    ("P0A80", "Hibrit batarya paketi değiştirilmeli"),
    ("U0001", "Yüksek hızlı CAN iletişim hattı"),
    ("U0073", "Kontrol modülü iletişim hattı A kapalı"),
    ("U0100", "ECM/PCM A ile iletişim koptu"),
    ("U0101", "Şanzıman kontrol modülü (TCM) ile iletişim koptu"),
    ("U0121", "ABS kontrol modülü ile iletişim koptu"),
    ("U0155", "Gösterge paneli (IPC) kontrol modülü ile iletişim koptu"),
    ("U0401", "ECM/PCM A'dan geçersiz veri alındı"),
];

/// Türkçe DTC açıklaması, kod tabloda varsa.
pub fn describe_tr(code: &str) -> Option<&'static str> {
    let upper = code.to_ascii_uppercase();
    DTC_TR_DESCRIPTIONS
        .iter()
        .find(|(c, _)| *c == upper)
        .map(|(_, d)| *d)
}

/// Türkçe açıklama veya kategori karşılığı genel ifade.
pub fn describe_or_generic_tr(code: &str) -> &'static str {
    if let Some(d) = describe_tr(code) {
        return d;
    }
    match code.as_bytes().first().map(|b| b.to_ascii_uppercase()) {
        Some(b'P') => "Güç aktarma organı kodu (üreticiye özgü veya çevrimdışı tabloda yok)",
        Some(b'C') => "Şasi kodu (üreticiye özgü veya çevrimdışı tabloda yok)",
        Some(b'B') => "Gövde kodu (üreticiye özgü veya çevrimdışı tabloda yok)",
        Some(b'U') => "Ağ/iletişim kodu (üreticiye özgü veya çevrimdışı tabloda yok)",
        _ => "Bilinmeyen DTC",
    }
}

/// Turkish description with OBDex fallback: built-in table first, then
/// the OBDex English title (when a database is supplied), then the
/// generic Turkish category text.
pub fn describe_tr_enriched(code: &str, obdex: Option<&crate::obdex::ObdexDb>) -> String {
    if let Some(tr) = describe_tr(code) {
        return tr.to_string();
    }
    if let Some(entry) = obdex.and_then(|db| db.lookup(code)) {
        if !entry.title_en.is_empty() {
            return entry.title_en.clone();
        }
    }
    describe_or_generic_tr(code).to_string()
}

/// UDS Arıza Tipi Baytı (FTB) Türkçe adı.
pub fn failure_type_name_tr(ftb: u8) -> &'static str {
    match ftb {
        0x00 => "Alt tip bilgisi yok",
        0x11 => "Devre Şaseye kısa devre",
        0x12 => "Devre beslemeye kısa devre",
        0x13 => "Devre açık (kopuk)",
        0x14 => "Devre Şaseye kısa devre veya açık",
        0x15 => "Devre aküye kısa devre veya açık",
        0x16 => "Devre voltajı eşik altında",
        0x17 => "Devre voltajı eşik üstünde",
        0x1F => "Devre aralıklı arıza",
        0x2F => "Sinyal geçersiz / genel arıza",
        _ => "Alt arıza tipi",
    }
}

fn digit_value(b: u8) -> Result<u8> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(Error::Protocol(format!("bad DTC digit '{}'", b as char))),
    }
}

/// Encode a 5-character DTC such as `P0301` into the 2-byte SAE J2012 /
/// OBD-II wire format (`[0x03, 0x01]`).
pub fn encode_sae(code: &str) -> Result<[u8; 2]> {
    let b = code.as_bytes();
    if b.len() != 5 {
        return Err(Error::Protocol(format!(
            "bad DTC '{code}' (expected 5 characters, e.g. P0301)"
        )));
    }
    let kind: u8 = match b[0].to_ascii_uppercase() {
        b'P' => 0,
        b'C' => 1,
        b'B' => 2,
        b'U' => 3,
        other => {
            return Err(Error::Protocol(format!(
                "bad DTC prefix '{}'",
                other as char
            )))
        }
    };
    let d0 = digit_value(b[1])?;
    if d0 > 3 {
        return Err(Error::Protocol(format!(
            "bad DTC '{code}': second character must be 0-3"
        )));
    }
    // SAE J2012 digits after the first one may be hexadecimal (e.g. P0A80,
    // P1A2B), which is why the decoder formats them as uppercase hex.
    let d1 = digit_value(b[2])?;
    let d2 = digit_value(b[3])?;
    let d3 = digit_value(b[4])?;
    Ok([(kind << 6) | (d0 << 4) | d1, (d2 << 4) | d3])
}

/// Decode the 2-byte SAE J2012 / OBD-II wire format into `P0301` style.
pub fn decode_sae(a: u8, b: u8) -> String {
    let prefix = match a >> 6 {
        0 => 'P',
        1 => 'C',
        2 => 'B',
        _ => 'U',
    };
    let d0 = (a >> 4) & 0x03;
    let d1 = a & 0x0F;
    let d2 = b >> 4;
    let d3 = b & 0x0F;
    format!("{prefix}{d0}{d1:X}{d2:X}{d3:X}")
}

/// Encode a 5-character DTC into the 3-byte ISO 14229 UDS format
/// (`[SAE hi, SAE lo, failure_type]`).
pub fn encode_uds(code: &str, failure_type: u8) -> Result<[u8; 3]> {
    let [a, b] = encode_sae(code)?;
    Ok([a, b, failure_type])
}

/// Decode the 3-byte ISO 14229 UDS DTC record into its 5-character code.
pub fn decode_uds(bytes: &[u8]) -> Result<String> {
    if bytes.len() < 3 {
        return Err(Error::Protocol("bad UDS DTC record length".into()));
    }
    Ok(decode_sae(bytes[0], bytes[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_descriptions_cover_every_code() {
        let en: std::collections::BTreeSet<&str> = DTC_DESCRIPTIONS.iter().map(|(c, _)| *c).collect();
        let tr: std::collections::BTreeSet<&str> =
            DTC_TR_DESCRIPTIONS.iter().map(|(c, _)| *c).collect();
        assert_eq!(en, tr, "TR table must cover exactly the EN codes");
        for (code, text) in DTC_TR_DESCRIPTIONS {
            assert!(!text.is_empty(), "{code} TR text empty");
            assert_eq!(describe_tr(code), Some(*text));
        }
        assert!(describe_tr("P0301").unwrap().contains("Silindir 1"));
        assert!(describe_tr("p0171").unwrap().contains("fakir"));
        assert!(describe_tr("P0420").unwrap().contains("Katalizör"));
        assert!(describe_tr("C1234").unwrap().contains("Tekerlek"));
        assert!(describe_tr("U0100").is_some());
        assert!(describe_tr("P9999").is_none());
        let generic = describe_or_generic_tr("P9999");
        assert!(generic.contains("Güç"), "unexpected generic TR: {generic}");
        assert_eq!(describe_or_generic_tr("X0000"), "Bilinmeyen DTC");
    }

    #[test]
    fn turkish_failure_type_names() {
        assert!(failure_type_name_tr(0x2F).contains("geçersiz"));
        assert!(failure_type_name_tr(0x13).contains("açık"));
        assert!(failure_type_name_tr(0x11).contains("Şaseye"));
        assert!(!failure_type_name_tr(0x00).is_empty());
        assert_eq!(failure_type_name_tr(0x77), "Alt arıza tipi");
        // Every EN-mapped FTB has a non-default TR name.
        for ftb in [0x00, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x1F, 0x2F] {
            assert_ne!(failure_type_name_tr(ftb), "Alt arıza tipi", "ftb 0x{ftb:02X}");
        }
    }

    #[test]
    fn turkish_covers_extended_common_codes() {
        // Batch translated from OBDex (CC0) English titles.
        assert!(describe_tr("P0001").unwrap().contains("Yakıt Miktar Regülatörü"));
        assert!(describe_tr("P0087").unwrap().contains("Çok Düşük"));
        assert!(describe_tr("P0105").unwrap().contains("MAP"));
        assert!(describe_tr("P0111").unwrap().contains("Emme Havası"));
        assert!(describe("P0001").is_some());
        assert!(describe("P0088").is_some());
    }

    #[test]
    fn turkish_covers_second_batch_from_obdex() {
        // Second batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe_tr("P0005").unwrap().contains("Yakıt Kapatma Valfi"));
        assert!(describe("P0005").unwrap().contains("Fuel Shutoff"));
        assert!(describe_tr("P003A").unwrap().contains("Öğrenme Sınırı"));
        assert!(describe_tr("P0040").unwrap().contains("Ters Bağlanmış"));
        assert!(describe_tr("P0403").unwrap().contains("EGR A Kontrol"));
        assert!(describe_tr("P0421").unwrap().contains("Katalizör 1"));
        assert!(describe_tr("P0452").unwrap().contains("EVAP"));
        assert!(describe_tr("P0602").unwrap().contains("Programlama Hatası"));
        assert!(describe_tr("P0730").unwrap().contains("Vites Oranı"));
        assert!(describe_tr("P006A").unwrap().contains("MAP"));
        assert!(describe_tr("P0742").unwrap().contains("Sürekli Devrede"));
        for code in [
            "P0008", "P0053", "P007B", "P0090", "P0410", "P0480", "P0561", "P0641",
            "P0717", "P0780",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_third_batch_from_obdex() {
        // Third batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe_tr("P0140").unwrap().contains("Aktivite Algılanmadı"));
        assert!(describe("P0140").unwrap().contains("No Activity"));
        assert!(describe_tr("P0170").unwrap().contains("Yakıt Trim"));
        assert!(describe_tr("P0190").unwrap().contains("Yakıt Rayı"));
        assert!(describe_tr("P0205").unwrap().contains("Silindir 5 Enjektör"));
        assert!(describe_tr("P0217").unwrap().contains("Aşırı Sıcaklık"));
        assert!(describe_tr("P0220").unwrap().contains("Gaz Kelebeği"));
        assert!(describe_tr("P0235").unwrap().contains("Basınç Sensörü"));
        assert!(describe_tr("P0244").unwrap().contains("Wastegate"));
        for code in [
            "P0148", "P0155", "P017A", "P0185", "P020A", "P023F", "P0249",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_fourth_batch_from_obdex() {
        // Fourth batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe_tr("P024A")
            .unwrap()
            .contains("Şarj Havası Soğutucusu Baypas Kontrolü A Aralık/Performans"));
        assert!(describe("P024B")
            .unwrap()
            .contains("Charge Air Cooler Bypass Control A Stuck"));
        assert!(describe_tr("P024E")
            .unwrap()
            .contains("Baypas Konum Sensörü A Devresi Düşük"));
        assert!(describe_tr("P0250")
            .unwrap()
            .contains("Wastegate Aktüatörü B Yüksek"));
        assert!(describe_tr("P0251")
            .unwrap()
            .contains("Enjeksiyon Pompası Yakıt Ölçüm Kontrolü A"));
        assert!(describe_tr("P025A")
            .unwrap()
            .contains("Yakıt Pompası Modülü A Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P0263").unwrap().contains("Silindir 1 Katkı/Denge"));
        assert!(describe_tr("P026C")
            .unwrap()
            .contains("Yakıt Enjeksiyon Miktarı A Beklenenden Düşük"));
        assert!(describe_tr("P026F")
            .unwrap()
            .contains("Soğutma Sıvısı Termostatı Performansı"));
        assert!(describe_tr("P027E")
            .unwrap()
            .contains("Soğuk Başlatma Yakıt Enjeksiyon Miktarı A Beklenenden Düşük"));
        assert!(describe_tr("P028C")
            .unwrap()
            .contains("Soğutma Fanı Açık Takılı Kaldı"));
        assert!(describe_tr("P0297").unwrap().contains("Araç Aşırı Hız Durumu"));
        assert!(describe_tr("P0298").unwrap().contains("Motor Yağı Aşırı Sıcaklık"));
        assert!(describe_tr("P029A")
            .unwrap()
            .contains("Silindir 1 - Yakıt Trim Üst Limitte"));
        assert!(describe_tr("P029D")
            .unwrap()
            .contains("Silindir 1 - Enjektör Sızıntısı"));
        assert!(describe_tr("P0309")
            .unwrap()
            .contains("Silindir 9 Ateşleme Hatası Algılandı"));
        assert!(describe_tr("P030A")
            .unwrap()
            .contains("Ateşleme A Kontrol Sinyali Devresi/Açık Devre"));
        assert!(describe_tr("P0313")
            .unwrap()
            .contains("Düşük Yakıtla Ateşleme Hatası Algılandı"));
        for code in [
            "P024D", "P024F", "P0257", "P0260", "P026E", "P027C", "P028F", "P0295",
            "P029B", "P030F", "P0312",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_fifth_batch_from_obdex() {
        // Fifth batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe_tr("P0314")
            .unwrap()
            .contains("Tek Silindir Ateşleme Hatası (Silindir Belirtilmedi)"));
        assert!(describe("P0316").unwrap().contains("First 1000 Revolutions"));
        assert!(describe_tr("P0316").unwrap().contains("İlk 1000 Devir"));
        assert!(describe_tr("P0318")
            .unwrap()
            .contains("Zorlu Yol Sensörü A Sinyal Devresi"));
        assert!(describe_tr("P031A")
            .unwrap()
            .contains("Ateşleme C Kontrol Sinyali Devresi/Açık Devre"));
        assert!(describe_tr("P0320")
            .unwrap()
            .contains("Ateşleme/Distribütör Motor Hızı Giriş Devresi"));
        assert!(describe_tr("P0322").unwrap().contains("Sinyal Yok"));
        assert!(describe_tr("P0324")
            .unwrap()
            .contains("Vuruntu/Yanma Titreşimi Kontrol Sistemi Hatası"));
        assert!(describe_tr("P0327")
            .unwrap()
            .contains("Vuruntu/Yanma Titreşim Sensörü A Devresi Düşük"));
        assert!(describe_tr("P032F")
            .unwrap()
            .contains("Yanmalı Motor Yetersiz Tork Üretiyor"));
        assert!(describe_tr("P033F")
            .unwrap()
            .contains("Krank Mili/Eksantrik Mili Senkronizasyon Kaybı"));
        assert!(describe_tr("P0341")
            .unwrap()
            .contains("Eksantrik Mili Konum Sensörü A Devresi Aralık/Performans Bank 1 veya Tek Sensör"));
        assert!(describe_tr("P0346")
            .unwrap()
            .contains("Eksantrik Mili Konum Sensörü A Devresi Aralık/Performans Bank 2"));
        assert!(describe_tr("P034C").unwrap().contains("İyon Algılama Sistemi Performansı"));
        assert!(describe_tr("P0355")
            .unwrap()
            .contains("Ateşleme Bobini E Birincil Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P0363")
            .unwrap()
            .contains("Ateşleme Hatası Algılandı - Yakıt Beslemesi Devre Dışı"));
        assert!(describe_tr("P0371").unwrap().contains("Çok Fazla Darbe"));
        assert!(describe_tr("P0374").unwrap().contains("Darbe Yok"));
        assert!(describe_tr("P037C")
            .unwrap()
            .contains("Soğuk Başlatma Eksantrik Mili Profili Sistemi Performansı"));
        assert!(describe_tr("P037E")
            .unwrap()
            .contains("Kızdırma Bujisi Algılama Devresi Düşük"));
        for code in [
            "P0317", "P031F", "P0321", "P0330", "P0334", "P033A", "P034B", "P0349",
            "P035F", "P0364", "P036F", "P037A", "P037D",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_sixth_batch_from_obdex() {
        // Sixth batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe("P037F").unwrap().contains("Glow Plug Sense Circuit High"));
        assert!(describe_tr("P037F")
            .unwrap()
            .contains("Kızdırma Bujisi Algılama Devresi Yüksek"));
        assert!(describe_tr("P0380")
            .unwrap()
            .contains("Kızdırma Bujisi/Isıtıcı Devresi A"));
        assert!(describe_tr("P0381")
            .unwrap()
            .contains("Kızdırma Bujisi/Isıtıcı Gösterge Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P0383")
            .unwrap()
            .contains("Kızdırma Bujisi Kontrol Modülü 1 Kontrol Devresi Düşük"));
        assert!(describe_tr("P0385")
            .unwrap()
            .contains("Krank Mili Konum Sensörü B Devresi"));
        assert!(describe_tr("P038A")
            .unwrap()
            .contains("Ateşleme I Kontrol Sinyali Devresi/Açık Devre"));
        assert!(describe_tr("P038F")
            .unwrap()
            .contains("Ateşleme J Kontrol Sinyali Devresi Yüksek"));
        assert!(describe_tr("P0390")
            .unwrap()
            .contains("Eksantrik Mili Konum Sensörü B Devresi Bank 2"));
        assert!(describe("P0395")
            .unwrap()
            .contains("Cylinder 1 Pressure Sensor Circuit"));
        assert!(describe_tr("P0395")
            .unwrap()
            .contains("Silindir 1 Basınç Sensörü Devresi"));
        assert!(describe_tr("P0399")
            .unwrap()
            .contains("Silindir 1 Basınç Sensörü Devresi Aralıklı/Düzensiz"));
        assert!(describe_tr("P039E").unwrap().contains("Silindir 1 Yanma Performansı"));
        assert!(describe_tr("P03A3")
            .unwrap()
            .contains("Silindir 2 Basınç Sensörü Devresi Aralıklı/Düzensiz"));
        assert!(describe_tr("P03AE").unwrap().contains("Silindir 3 Basınç Çok Düşük"));
        assert!(describe_tr("P03B7")
            .unwrap()
            .contains("Silindir 4 Basınç Sensörü Devresi Aralıklı/Düzensiz"));
        assert!(describe_tr("P03C0")
            .unwrap()
            .contains("Silindir 5 Basınç Sensörü Devresi Yüksek"));
        assert!(describe_tr("P03CC").unwrap().contains("Silindir 6 Basınç Çok Düşük"));
        assert!(describe_tr("P03D9").unwrap().contains("Silindir 7 Basınç Sapması Yüksek"));
        assert!(describe("P03DE")
            .unwrap()
            .contains("Cylinder 8 Pressure Sensor Circuit High"));
        assert!(describe_tr("P03DC")
            .unwrap()
            .contains("Silindir 8 Basınç Sensörü Devresi Aralık/Performans"));
        assert!(describe_tr("P03DE")
            .unwrap()
            .contains("Silindir 8 Basınç Sensörü Devresi Yüksek"));
        for code in [
            "P0382", "P0389", "P038D", "P0394", "P039B", "P03A0", "P03AF", "P03B2",
            "P03BF", "P03C9", "P03D5", "P03DD",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_seventh_batch_from_obdex() {
        // Seventh batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe("P03DF")
            .unwrap()
            .contains("Cylinder 8 Pressure Sensor Circuit Intermittent/Erratic"));
        assert!(describe_tr("P03DF")
            .unwrap()
            .contains("Silindir 8 Basınç Sensörü Devresi Aralıklı/Düzensiz"));
        assert!(describe_tr("P03E4").unwrap().contains("Silindir 8 Yanma Performansı"));
        assert!(describe_tr("P03E5")
            .unwrap()
            .contains("A Eksantrik Mili Konum Aktüatörü Konum Sensörü C Devresi Bank 1"));
        assert!(describe_tr("P03E9")
            .unwrap()
            .contains("A Eksantrik Mili Profili Aktüatörü Konum Sensörü A Öğrenme Sınırını Aştı"));
        assert!(describe_tr("P03EC")
            .unwrap()
            .contains("A Eksantrik Mili Profili Aktüatörü C Kontrol Devresi/Açık Devre Bank 1"));
        assert!(describe_tr("P03F4")
            .unwrap()
            .contains("B Eksantrik Mili Profili Aktüatörü C Kontrol Performansı/Kapalı Takılı Kaldı Bank 1"));
        assert!(describe_tr("P03FA")
            .unwrap()
            .contains("Ateşleme K Kontrol Sinyali Devresi/Açık Devre"));
        assert!(describe_tr("P03FF")
            .unwrap()
            .contains("Ateşleme L Kontrol Sinyali Devresi Yüksek"));
        assert!(describe_tr("P0409").unwrap().contains("EGR Sensörü A Devresi"));
        assert!(describe_tr("P040F")
            .unwrap()
            .contains("EGR Sıcaklık Sensörü A/B Korelasyonu"));
        assert!(describe_tr("P0412")
            .unwrap()
            .contains("İkincil Hava Sistemi Anahtarlama Valfi A Devresi"));
        assert!(describe_tr("P0414")
            .unwrap()
            .contains("İkincil Hava Sistemi Anahtarlama Valfi A Devresi Kısa Devre"));
        assert!(describe_tr("P0418")
            .unwrap()
            .contains("İkincil Hava Sistemi Kontrolü A Devresi"));
        assert!(describe_tr("P0423")
            .unwrap()
            .contains("Isıtmalı Katalizör Verimi Eşik Değerin Altında Bank 1"));
        assert!(describe("P0425")
            .unwrap()
            .contains("Catalyst Temperature Sensor Circuit Bank 1 Sensor 1"));
        assert!(describe_tr("P0425")
            .unwrap()
            .contains("Katalizör Sıcaklık Sensörü Devresi Bank 1 Sensör 1"));
        assert!(describe_tr("P042E")
            .unwrap()
            .contains("EGR A Kontrolü Açık Takılı Kaldı"));
        assert!(describe_tr("P0432")
            .unwrap()
            .contains("Katalizör 2 Verimi Eşik Değerin Altında Bank 2"));
        assert!(describe_tr("P043E")
            .unwrap()
            .contains("EVAP Sistemi Kaçak Algılama Referans Orifisi Düşük Akış"));
        assert!(describe_tr("P0447")
            .unwrap()
            .contains("EVAP Sistemi Havalandırma Kontrol Devresi Açık"));
        assert!(describe_tr("P044A").unwrap().contains("EGR Sensörü C Devresi"));
        assert!(describe_tr("P0454")
            .unwrap()
            .contains("EVAP Sistemi Basınç Sensörü/Şalteri A Devresi Aralıklı"));
        assert!(describe_tr("P0457")
            .unwrap()
            .contains("Yakıt Kapağı Gevşek/Açık"));
        assert!(describe_tr("P0459")
            .unwrap()
            .contains("EVAP Sistemi Purj Kontrol Valfi A Devresi Yüksek"));
        for code in [
            "P03E0", "P03E8", "P03F0", "P03F9", "P03FD", "P040A", "P0416", "P041C",
            "P0431", "P0439", "P044E", "P0458",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_eighth_batch_from_obdex() {
        // Eighth batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe("P045A").unwrap().contains("EGR B Control Circuit"));
        assert!(describe_tr("P045A").unwrap().contains("EGR B Kontrol Devresi"));
        assert!(describe_tr("P045E")
            .unwrap()
            .contains("EGR B Kontrolü Açık Takılı Kaldı"));
        assert!(describe_tr("P0464")
            .unwrap()
            .contains("Yakıt Seviye Sensörü A Devresi Aralıklı"));
        assert!(describe_tr("P0465")
            .unwrap()
            .contains("EVAP Purj Akış Sensörü Devresi"));
        assert!(describe_tr("P046A")
            .unwrap()
            .contains("Katalizör Sıcaklık Sensörü 1/2 Korelasyonu Bank 1"));
        assert!(describe("P0470")
            .unwrap()
            .contains("Exhaust Pressure Sensor A Circuit"));
        assert!(describe_tr("P0470")
            .unwrap()
            .contains("Egzoz Basınç Sensörü A Devresi"));
        assert!(describe_tr("P047F")
            .unwrap()
            .contains("Egzoz Basınç Kontrol Valfi A Açık Takılı Kaldı"));
        assert!(describe_tr("P0483")
            .unwrap()
            .contains("Fan Mantıksal Tutarlılık Kontrolü"));
        assert!(describe_tr("P0487")
            .unwrap()
            .contains("EGR Gaz Kelebeği Kontrol Devresi A/Açık"));
        assert!(describe_tr("P048B")
            .unwrap()
            .contains("Egzoz Basınç Kontrol Valfi A Konum Sensörü/Şalteri Devresi"));
        assert!(describe_tr("P0491")
            .unwrap()
            .contains("İkincil Hava Sistemi Yetersiz Akış Bank 1"));
        assert!(describe_tr("P0493").unwrap().contains("Fan Aşırı Hız"));
        assert!(describe("P0496")
            .unwrap()
            .contains("EVAP System High Purge Flow"));
        assert!(describe_tr("P0496")
            .unwrap()
            .contains("EVAP Sistemi Yüksek Purj Akışı"));
        assert!(describe_tr("P049D")
            .unwrap()
            .contains("EGR A Kontrol Konumu Öğrenme Sınırını Aştı"));
        assert!(describe_tr("P04A4")
            .unwrap()
            .contains("Egzoz Basınç Kontrol Valfi B Açık Takılı Kaldı"));
        assert!(describe_tr("P04AB")
            .unwrap()
            .contains("EVAP Sistemi Purj Kontrol Valfi B Devresi/Açık Devre"));
        assert!(describe_tr("P04B0")
            .unwrap()
            .contains("Yakıt Dolum Buharı Kontrol Valfi Devresi/Açık Devre"));
        assert!(describe_tr("P04B5")
            .unwrap()
            .contains("Yakıt Dolum Kapağı Açık Takılı Kaldı"));
        assert!(describe("P04B8")
            .unwrap()
            .contains("Fuel Fill Door Position Sensor/Switch Circuit"));
        assert!(describe("P04BE")
            .unwrap()
            .contains("Fuel Fill Door Lock Control Circuit High"));
        assert!(describe_tr("P04BE")
            .unwrap()
            .contains("Yakıt Dolum Kapağı Kilit Kontrol Devresi Yüksek"));
        for code in [
            "P045C", "P0468", "P046F", "P0474", "P047C", "P048A", "P048F", "P0490",
            "P049C", "P04A3", "P04AD", "P04BC",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_ninth_batch_from_obdex() {
        // Ninth batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe("P04C0")
            .unwrap()
            .contains("Fuel Fill Door Unlock Control Range/Performance"));
        assert!(describe_tr("P04C0")
            .unwrap()
            .contains("Yakıt Dolum Kapağı Kilit Açma Kontrolü Aralık/Performans"));
        assert!(describe_tr("P04C3")
            .unwrap()
            .contains("Yakıt Dolum Kapağı Kilit Konum Sensörü/Şalteri Devresi"));
        assert!(describe_tr("P04C9")
            .unwrap()
            .contains("Yakıt Dolum Kapağı Açma İsteği Sensörü/Şalteri Performansı/Kapalı Takılı Kaldı"));
        assert!(describe_tr("P04CD")
            .unwrap()
            .contains("Yakıt Dolum Kapağı Açma İsteği Sensörü/Şalteri Açık Takılı Kaldı"));
        assert!(describe_tr("P04CE")
            .unwrap()
            .contains("EGR Sıcaklık Sensörü C Devresi"));
        assert!(describe_tr("P04D3")
            .unwrap()
            .contains("Egzoz Freni Giriş Devresi"));
        assert!(describe("P04D8")
            .unwrap()
            .contains("Excessive Time To Enter Closed Loop EGR Control"));
        assert!(describe_tr("P04D8")
            .unwrap()
            .contains("Kapalı Çevrim EGR Kontrolüne Giriş Süresi Aşırı Uzun"));
        assert!(describe_tr("P04DB")
            .unwrap()
            .contains("Karter Havalandırma Sistemi Bağlantısı Kesik"));
        assert!(describe_tr("P04DF")
            .unwrap()
            .contains("EVAP Sistemi Purj Kontrol Valfi A Performans/Açık Takılı Kaldı"));
        assert!(describe_tr("P04E1")
            .unwrap()
            .contains("Karter Havalandırma Hortumu Bağlantı Sensörü Devresi"));
        assert!(describe_tr("P04E5")
            .unwrap()
            .contains("EGR Sıcaklık Sensörü D Devresi"));
        assert!(describe("P04EA")
            .unwrap()
            .contains("EVAP System Small Leak Detected - Fuel Tank Side"));
        assert!(describe_tr("P04EA")
            .unwrap()
            .contains("EVAP Sisteminde Küçük Kaçak Algılandı - Yakıt Tankı Tarafı"));
        assert!(describe_tr("P04EE")
            .unwrap()
            .contains("EVAP Sisteminde Çok Küçük Kaçak Algılandı - Temiz Hava Tarafı"));
        assert!(describe_tr("P04F0")
            .unwrap()
            .contains("EVAP Sistemi Yüksek Yük Purj Hattı A Performansı"));
        assert!(describe_tr("P04F2")
            .unwrap()
            .contains("Katalizör Isıtıcı Besleme Gerilimi Bank 1"));
        assert!(describe_tr("P04F4")
            .unwrap()
            .contains("Katalizör Isıtıcı Devresi Düşük Bank 1"));
        assert!(describe_tr("P04FA")
            .unwrap()
            .contains("EGR A Kontrolü Sıcaklığı Çok Yüksek"));
        assert!(describe_tr("P04FD")
            .unwrap()
            .contains("EGR Aktüatörü A Kontrol İşlemcisi Performansı"));
        assert!(describe("P0503")
            .unwrap()
            .contains("Vehicle Speed Sensor A Circuit Intermittent/Erratic/High"));
        assert!(describe_tr("P0503")
            .unwrap()
            .contains("Araç Hız Sensörü A Devresi Aralıklı/Düzensiz/Yüksek"));
        assert!(describe_tr("P0504").unwrap().contains("Fren Şalteri A/B Korelasyonu"));
        assert!(describe_tr("P050D").unwrap().contains("Soğuk Başlatma Düzensiz Rölanti"));
        assert!(describe_tr("P0513").unwrap().contains("Yanlış İmmobilizer Anahtarı"));
        assert!(describe_tr("P051F").unwrap().contains("PCV Filtresi Kısıtlı"));
        assert!(describe("P0524").unwrap().contains("Engine Oil Pressure Too Low"));
        assert!(describe_tr("P0524").unwrap().contains("Motor Yağ Basıncı Çok Düşük"));
        assert!(describe_tr("P0528")
            .unwrap()
            .contains("Fan Hız Sensörü Devresi Sinyal Yok"));
        for code in [
            "P04C2", "P04CB", "P04D2", "P04E9", "P04F9", "P0508", "P0510", "P0518",
            "P051E", "P0527", "P0529",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_tenth_batch_from_obdex() {
        // Tenth batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe("P052A")
            .unwrap()
            .contains("Cold Start A Camshaft Position Timing Over-Advanced Bank 1"));
        assert!(describe_tr("P052A")
            .unwrap()
            .contains("Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Aşırı Erken Bank 1"));
        assert!(describe_tr("P052D")
            .unwrap()
            .contains("Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Aşırı Geç Bank 2"));
        assert!(describe_tr("P052E")
            .unwrap()
            .contains("PCV Düzenleyici Valf Performansı"));
        assert!(describe_tr("P052F")
            .unwrap()
            .contains("Kızdırma Bujisi Kontrol Modülü 1 Sistem Gerilimi"));
        assert!(describe("P0530")
            .unwrap()
            .contains("A/C Refrigerant Pressure Sensor A Circuit"));
        assert!(describe_tr("P0530")
            .unwrap()
            .contains("A/C Soğutucu Akışkan Basınç Sensörü A Devresi"));
        assert!(describe_tr("P0534").unwrap().contains("A/C Soğutucu Akışkan Şarj Kaybı"));
        assert!(describe_tr("P0539")
            .unwrap()
            .contains("A/C Evaporatör Sıcaklık Sensörü Devresi Aralıklı"));
        assert!(describe_tr("P053A")
            .unwrap()
            .contains("PCV Isıtıcı A Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P053E").unwrap().contains("Karter Basıncı Çok Yüksek"));
        assert!(describe_tr("P0540")
            .unwrap()
            .contains("Emme Havası Isıtıcısı A Devresi"));
        assert!(describe("P0544")
            .unwrap()
            .contains("Exhaust Gas Temperature Sensor Circuit Bank 1 Sensor 1"));
        assert!(describe_tr("P0544")
            .unwrap()
            .contains("Egzoz Gazı Sıcaklık Sensörü Devresi Bank 1 Sensör 1"));
        assert!(describe_tr("P054C")
            .unwrap()
            .contains("Soğuk Başlatma B Eksantrik Mili Konum Zamanlaması Aşırı Erken Bank 2"));
        assert!(describe_tr("P054E")
            .unwrap()
            .contains("Rölanti Kontrol Sistemi Yakıt Miktarı Beklenenden Düşük"));
        assert!(describe_tr("P0550")
            .unwrap()
            .contains("Hidrolik Direksiyon Basınç Sensörü/Şalteri Devresi"));
        assert!(describe_tr("P0555")
            .unwrap()
            .contains("Fren Desteği Basınç Sensörü Devresi"));
        assert!(describe_tr("P055A")
            .unwrap()
            .contains("Motor Yağ Basıncı Sensörü/Şalteri B Devresi"));
        assert!(describe_tr("P055F").unwrap().contains("Motor Yağ Basıncı Aralık Dışında"));
        assert!(describe_tr("P0564")
            .unwrap()
            .contains("Hız Sabitleyici Çok Fonksiyonlu Giriş A Devresi"));
        assert!(describe("P056D")
            .unwrap()
            .contains("Reductant Control Module System Voltage"));
        assert!(describe_tr("P056D")
            .unwrap()
            .contains("Redüktan (AdBlue) Kontrol Modülü Sistem Gerilimi"));
        assert!(describe_tr("P0578")
            .unwrap()
            .contains("Hız Sabitleyici Çok Fonksiyonlu Giriş A Devresi Takılı Kaldı"));
        assert!(describe_tr("P057A")
            .unwrap()
            .contains("Fren Pedalı Konum Sensörü A Devresi/Açık Devre"));
        assert!(describe_tr("P0585")
            .unwrap()
            .contains("Hız Sabitleyici Çok Fonksiyonlu Giriş A/B Korelasyonu"));
        assert!(describe("P058A").unwrap().contains("Battery Monitor Module Performance"));
        assert!(describe_tr("P058A")
            .unwrap()
            .contains("Akü İzleme Modülü Performansı"));
        assert!(describe_tr("P0590")
            .unwrap()
            .contains("Hız Sabitleyici Çok Fonksiyonlu Giriş B Devresi Takılı Kaldı"));
        for code in [
            "P052C", "P0531", "P053F", "P0543", "P0549", "P054F", "P0552", "P056C",
            "P0574", "P058A", "P058E", "P0590",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_eleventh_batch_from_obdex() {
        // Eleventh batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe("P059A")
            .unwrap()
            .contains("Active Grille Air Shutter A Position Sensor Circuit"));
        assert!(describe_tr("P0591")
            .unwrap()
            .contains("Hız Sabitleyici Çok Fonksiyonlu Giriş B Devresi Aralık/Performans"));
        assert!(describe_tr("P0594")
            .unwrap()
            .contains("Hız Sabitleyici Servo Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P0597")
            .unwrap()
            .contains("Termostat Isıtıcı Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P059A")
            .unwrap()
            .contains("Aktif Izgara Hava Panjuru A Konum Sensörü Devresi"));
        assert!(describe_tr("P059F")
            .unwrap()
            .contains("Aktif Izgara Hava Panjuru A Performansı/Kapalı Takılı Kaldı"));
        assert!(describe_tr("P05A0")
            .unwrap()
            .contains("Aktif Izgara Hava Panjuru A Açık Takılı Kaldı"));
        assert!(describe_tr("P05A1")
            .unwrap()
            .contains("Min/Maks Durma Noktası Performansı"));
        assert!(describe_tr("P05A6")
            .unwrap()
            .contains("Aktif Izgara Hava Panjuru A Besleme Gerilimi Devresi/Açık Devre"));
        assert!(describe_tr("P05B0")
            .unwrap()
            .contains("Aktif Izgara Hava Panjuru B Konum Sensörü Min/Maks Durma Noktası Performansı"));
        assert!(describe("P05B8")
            .unwrap()
            .contains("Restraint Deployment Signal Circuit/Open"));
        assert!(describe_tr("P05B8")
            .unwrap()
            .contains("Kısıtlama Sistemi Açılma Sinyali Devresi/Açık Devre"));
        assert!(describe_tr("P05BB").unwrap().contains("Kısıtlama Sistemi Açıldı"));
        assert!(describe_tr("P05BC")
            .unwrap()
            .contains("Start-Stop Modu Şalteri Devresi/Açık Devre"));
        assert!(describe_tr("P05C0")
            .unwrap()
            .contains("Aktif Izgara Hava Panjuru Modülü A Aşırı Sıcaklık"));
        assert!(describe("P05C2")
            .unwrap()
            .contains("Engine Coolant Pressure Sensor Circuit"));
        assert!(describe_tr("P05C2")
            .unwrap()
            .contains("Motor Soğutma Sıvısı Basınç Sensörü Devresi"));
        assert!(describe_tr("P05C7")
            .unwrap()
            .contains("Ekonomi Modu Şalteri Devresi/Açık Devre"));
        assert!(describe_tr("P05CB")
            .unwrap()
            .contains("Araç Donanımı Uyumsuzluğu"));
        assert!(describe_tr("P05CC")
            .unwrap()
            .contains("Soğuk Başlatma A Eksantrik Mili Konum Zamanlaması Performansı Bank 1"));
        assert!(describe_tr("P05D0")
            .unwrap()
            .contains("Sürüş Modu Seçme Şalteri A Devresi"));
        assert!(describe_tr("P05D8")
            .unwrap()
            .contains("PCV Düzenleyici Valf Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P05DB")
            .unwrap()
            .contains("Fren Pedalı Konum Sensörü B Devresi/Açık Devre"));
        assert!(describe_tr("P05E0")
            .unwrap()
            .contains("Fren Pedalı Konum Sensörü A/B Korelasyonu"));
        assert!(describe_tr("P05E3")
            .unwrap()
            .contains("Park Freni Sensörü/Şalteri Devresi"));
        assert!(describe_tr("P05E8")
            .unwrap()
            .contains("Motor Yağı Baypas Valfi Kontrol Devresi/Açık Devre"));
        assert!(describe("P05EB")
            .unwrap()
            .contains("Cold Start SCR NOx Catalyst Inlet Temperature Too Low"));
        assert!(describe_tr("P05EB")
            .unwrap()
            .contains("Soğuk Başlatma SCR NOx Katalizör Giriş Sıcaklığı Çok Düşük"));
        assert!(describe_tr("P05ED")
            .unwrap()
            .contains("Redüktan Isıtıcı Kontrol Modülü Besleme Gerilimi"));
        assert!(describe("P05F0")
            .unwrap()
            .contains("Reductant Pump Supply Voltage Circuit High"));
        assert!(describe_tr("P05F0")
            .unwrap()
            .contains("Redüktan Pompa Besleme Gerilimi Devresi Yüksek"));
        for code in [
            "P0592", "P0599", "P05A4", "P05AD", "P05B4", "P05C1", "P05CA", "P05CF",
            "P05D4", "P05DF", "P05E7", "P05EF",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_twelfth_batch_from_obdex() {
        // Twelfth batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe("P05F1")
            .unwrap()
            .contains("Reductant Pump Supply Voltage Circuit Stuck On"));
        assert!(describe_tr("P05F1")
            .unwrap()
            .contains("Redüktan Pompa Besleme Gerilimi Devresi Açık Takılı Kaldı"));
        assert!(describe_tr("P05F2")
            .unwrap()
            .contains("Redüktan Pompa Besleme Gerilimi Devresi Kapalı Takılı Kaldı"));
        assert!(describe("P05F3")
            .unwrap()
            .contains("Exhaust Aftertreatment Power Relay Control Circuit/Open"));
        assert!(describe_tr("P05F3")
            .unwrap()
            .contains("Egzoz Son İşlem Güç Rölesi Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P05F8")
            .unwrap()
            .contains("Redüktan Isıtıcı Kontrol Modülü Performansı"));
        assert!(describe_tr("P05F9")
            .unwrap()
            .contains("Start-Stop Durum Sinyali Devresi"));
        assert!(describe_tr("P05FC")
            .unwrap()
            .contains("Soğuk Başlatma Yakıt Basıncı Performansı Bank 2"));
        assert!(describe("P05FD")
            .unwrap()
            .contains("Turbocharger/Supercharger Boost Control A Temperature Too High"));
        assert!(describe_tr("P05FD")
            .unwrap()
            .contains("Turbo/Süperşarj Basınç Kontrolü A Sıcaklığı Çok Yüksek"));
        assert!(describe_tr("P05FE")
            .unwrap()
            .contains("Aktif Izgara Hava Panjuru C Performansı/Kapalı Takılı Kaldı"));
        assert!(describe_tr("P05FF")
            .unwrap()
            .contains("Fren Basıncı Sensörü/Fren Pedalı Konum Sensörü Korelasyonu"));
        assert!(describe_tr("P0608")
            .unwrap()
            .contains("Kontrol Modülü Hız Sinyali Çıkışı A"));
        assert!(describe_tr("P060A")
            .unwrap()
            .contains("Kontrol Modülü Dahili İzleme İşlemcisi Performansı"));
        assert!(describe_tr("P0611")
            .unwrap()
            .contains("Yakıt Enjektörü Kontrol Modülü Performansı"));
        assert!(describe("P0613").unwrap().contains("TCM Processor"));
        assert!(describe_tr("P0614")
            .unwrap()
            .contains("Motor Kontrol Modülü/Şanzıman Kontrol Modülü Uyumsuz"));
        assert!(describe_tr("P0622")
            .unwrap()
            .contains("Alternatör Alan/Klemens F Devresi"));
        assert!(describe_tr("P0632")
            .unwrap()
            .contains("Kilometre Sayacı Programlanmamış"));
        assert!(describe("P064F")
            .unwrap()
            .contains("Unauthorized Software/Calibration Detected"));
        assert!(describe_tr("P064F")
            .unwrap()
            .contains("Yetkisiz Yazılım/Kalibrasyon Algılandı"));
        assert!(describe_tr("P0651")
            .unwrap()
            .contains("Sensör Referans Gerilimi B Devresi/Açık Devre"));
        assert!(describe("P065D")
            .unwrap()
            .contains("Reductant System Malfunction Lamp Control Circuit"));
        assert!(describe_tr("P065D")
            .unwrap()
            .contains("Redüktan Sistemi Arıza Lambası Kontrol Devresi"));
        assert!(describe_tr("P0660")
            .unwrap()
            .contains("Emme Manifoldu Ayar Valfi Kontrol Devresi/Açık Devre Bank 1"));
        assert!(describe_tr("P0664")
            .unwrap()
            .contains("Emme Manifoldu Ayar Valfi Kontrol Devresi Düşük Bank 2"));
        for code in [
            "P05F5", "P05FB", "P0609", "P0610", "P0619", "P062A", "P0637", "P0644",
            "P0654", "P065A", "P0662",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn turkish_covers_thirteenth_batch_from_obdex() {
        // Thirteenth batch translated from OBDex (CC0) EN+DE titles.
        assert!(describe("P0665")
            .unwrap()
            .contains("Intake Manifold Tuning Valve Control Circuit High Bank 2"));
        assert!(describe_tr("P0665")
            .unwrap()
            .contains("Emme Manifoldu Ayar Valfi Kontrol Devresi Yüksek Bank 2"));
        assert!(describe_tr("P0666")
            .unwrap()
            .contains("Kontrol Modülü Dahili Sıcaklık Sensörü A Devresi"));
        assert!(describe_tr("P066A")
            .unwrap()
            .contains("Silindir 1 Kızdırma Bujisi Kontrol Devresi Düşük"));
        assert!(describe("P0670")
            .unwrap()
            .contains("Glow Plug Control Module 1 Control Circuit/Open"));
        assert!(describe_tr("P0670")
            .unwrap()
            .contains("Kızdırma Bujisi Kontrol Modülü 1 Kontrol Devresi/Açık Devre"));
        assert!(describe_tr("P0679")
            .unwrap()
            .contains("Silindir 9 Kızdırma Bujisi Devresi/Açık Devre"));
        assert!(describe_tr("P0680")
            .unwrap()
            .contains("Silindir 10 Kızdırma Bujisi Devresi/Açık Devre"));
        assert!(describe_tr("P0683")
            .unwrap()
            .contains("Kızdırma Bujisi Kontrol Modülü 1 - Motor Kontrol Modülü İletişim Devresi"));
        assert!(describe_tr("P068A")
            .unwrap()
            .contains("Motor Kontrol Modülü Güç Rölesi Enerjisiz Kalma Performansı Çok Erken"));
        assert!(describe_tr("P0691").unwrap().contains("Fan 1 Kontrol Devresi Düşük"));
        assert!(describe_tr("P069E")
            .unwrap()
            .contains("Yakıt Pompası Kontrol Modülü Motor Arıza Lambası Yakmayı Talep Ediyor"));
        assert!(describe_tr("P06A0")
            .unwrap()
            .contains("Değişken A/C Kompresörü Kontrol Devresi"));
        assert!(describe_tr("P06A3")
            .unwrap()
            .contains("Sensör Referans Gerilimi D Devresi/Açık Devre"));
        assert!(describe_tr("P06A6")
            .unwrap()
            .contains("Sensör Referans Gerilimi A Devresi Aralık/Performans"));
        assert!(describe_tr("P06AA")
            .unwrap()
            .contains("Kontrol Modülü Dahili Sıcaklığı B Çok Yüksek"));
        assert!(describe("P06AF")
            .unwrap()
            .contains("Torque Management System Forced Engine Shutdown"));
        assert!(describe_tr("P06AF")
            .unwrap()
            .contains("Tork Yönetim Sistemi Zorunlu Motor Kapatma"));
        assert!(describe_tr("P06B0")
            .unwrap()
            .contains("Sensör Güç Beslemesi A Devresi/Açık Devre"));
        assert!(describe("P06B8")
            .unwrap()
            .contains("Non-Volatile Random Access Memory (NVRAM) Error"));
        assert!(describe_tr("P06B6")
            .unwrap()
            .contains("Kontrol Modülü Dahili Vuruntu/Yanma Titreşim Sensörü İşlemcisi 1 Performansı"));
        assert!(describe_tr("P06B8")
            .unwrap()
            .contains("Kontrol Modülü Dahili Uçucu Olmayan Rastgele Erişim Belleği (NVRAM) Hatası"));
        assert!(describe_tr("P06C4")
            .unwrap()
            .contains("Silindir 12 Kızdırma Bujisi Devresi Aralık/Performans"));
        assert!(describe("P06C7")
            .unwrap()
            .contains("Cylinder 3 Glow Plug Incorrect"));
        assert!(describe_tr("P06C7")
            .unwrap()
            .contains("Silindir 3 Kızdırma Bujisi Hatalı"));
        assert!(describe("P06C8")
            .unwrap()
            .contains("Cylinder 4 Glow Plug Incorrect"));
        assert!(describe_tr("P06C8")
            .unwrap()
            .contains("Silindir 4 Kızdırma Bujisi Hatalı"));
        assert!(describe_tr("P06DD")
            .unwrap()
            .contains("Motor Yağ Basıncı Kontrol Devresi Performans/Sürekli Kapalı"));
        assert!(describe("P06FF")
            .unwrap()
            .contains("Economy Mode Lamp Control Circuit"));
        assert!(describe_tr("P06FF")
            .unwrap()
            .contains("Ekonomi Modu Lamba Kontrol Devresi"));
        for code in [
            "P0669", "P0674", "P068F", "P0695", "P0699", "P06A2", "P06AC", "P06B2",
            "P06B7", "P06C0",
        ] {
            assert!(describe(code).is_some(), "EN missing {code}");
            assert!(describe_tr(code).is_some(), "TR missing {code}");
        }
    }

    #[test]
    fn describe_tr_enriched_falls_back_to_obdex_title() {
        let db = crate::obdex::ObdexDb::parse_yaml(
            "- code: P2ABC\n  title:\n    en: Cylinder 4 Glow Plug Incorrect\n",
        )
        .unwrap();
        // Built-in TR wins when present.
        assert!(describe_tr_enriched("P0301", Some(&db)).contains("Silindir"));
        // OBDex title used when no built-in TR translation exists.
        assert_eq!(
            describe_tr_enriched("P2ABC", Some(&db)),
            "Cylinder 4 Glow Plug Incorrect"
        );
        // Generic TR fallback without a database.
        assert!(describe_tr_enriched("P9999", None).contains("Güç"));
        assert!(describe_tr_enriched("P9999", Some(&db)).contains("Güç"));
    }

    #[test]
    fn sae_roundtrip() {
        assert_eq!(encode_sae("P0301").unwrap(), [0x03, 0x01]);
        assert_eq!(encode_sae("P0420").unwrap(), [0x04, 0x20]);
        assert_eq!(encode_sae("U0158").unwrap(), [0xC1, 0x58]);
        assert_eq!(decode_sae(0x03, 0x01), "P0301");
        assert_eq!(decode_sae(0xC1, 0x58), "U0158");
        for code in ["P0301", "C1234", "B1000", "U0100", "P0A80", "C0035"] {
            let [a, b] = encode_sae(code).unwrap();
            assert_eq!(decode_sae(a, b), code);
        }
    }

    #[test]
    fn uds_roundtrip_with_failure_type() {
        let raw = encode_uds("P0301", 0x2F).unwrap();
        assert_eq!(raw, [0x03, 0x01, 0x2F]);
        assert_eq!(decode_uds(&raw).unwrap(), "P0301");
        assert_eq!(failure_type_name(0x2F), "Signal invalid / general failure");
    }

    #[test]
    fn rejects_malformed_codes() {
        assert!(encode_sae("P301").is_err());
        assert!(encode_sae("X0301").is_err());
        assert!(encode_sae("P4301").is_err());
        assert!(encode_sae("P0G01").is_err());
        assert!(decode_uds(&[0x03, 0x01]).is_err());
    }

    #[test]
    fn descriptions_cover_common_and_brand_codes() {
        assert!(describe("P0301").unwrap().contains("Cylinder 1 misfire"));
        assert!(describe("C1234").unwrap().contains("Wheel speed"));
        assert!(describe("p0420").unwrap().contains("Catalyst"));
        assert!(describe("P9999").is_none());
        assert!(describe_or_generic("P9999").contains("Powertrain"));
    }
}
