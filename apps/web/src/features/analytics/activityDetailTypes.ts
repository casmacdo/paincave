import type {
  RideDetailResponse,
  RideRecord,
  UnitSystem,
} from "./analyticsTypes";

export interface RidePatchPayload {
  name?: string;
  notes?: string;
  rpe?: number | null;
  feel?: number | null;
  upload_strava?: boolean;
}

export interface ActivityDetailModalProps {
  rideUuid?: string | null;
  ride_uuid?: string | null;
  selectedRideUuid?: string | null;
  open?: boolean;
  isOpen?: boolean;
  visible?: boolean;
  units?: UnitSystem | string | null;
  athlete?: { units?: UnitSystem | string | null } | null;
  profile?: { units?: UnitSystem | string | null } | null;
  initialDetail?: RideDetailResponse | null;
  detail?: RideDetailResponse | null;
  initialRide?: RideRecord | null;
  ride?: RideRecord | null;
  activity?: RideRecord | null;
  onClose?: () => void;
  onDismiss?: () => void;
  onChanged?: (rideUuid?: string) => void;
  onChange?: (rideUuid?: string) => void;
  onDeleted?: (rideUuid?: string) => void;
  onDelete?: (rideUuid: string) => Promise<unknown>;
  onRetryStrava?: (rideUuid: string) => Promise<unknown>;
  onExtractRoute?: (rideUuid: string) => Promise<unknown>;
  onPatch?: (
    rideUuid: string,
    payload: RidePatchPayload,
  ) => Promise<unknown>;
  onLoadDetail?: (
    rideUuid: string,
  ) => Promise<RideDetailResponse | RideRecord>;
  onLoadRide?: (
    rideUuid: string,
  ) => Promise<RideDetailResponse | RideRecord>;
  onLoadProfile?: () => Promise<{
    profile?: { units?: UnitSystem | string | null } | null;
  }>;
}
