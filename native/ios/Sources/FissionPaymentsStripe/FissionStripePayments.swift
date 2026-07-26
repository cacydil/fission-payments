import Foundation
import StripePaymentSheet
import UIKit

public final class FissionStripePayments: FissionNativeCapability {
    public let name = "fission.payments.present_payment"

    public init() {}

    public func present(requestID: UInt64, payload: Data, completion: @escaping (Result<Data, Error>) -> Void) {
        guard
            let request = try? JSONSerialization.jsonObject(with: payload) as? [String: Any],
            let session = request["session"] as? [String: Any],
            let clientSecret = session["client_secret"] as? String,
            let publishableKey = session["publishable_key"] as? String,
            let paymentRequest = session["request"] as? [String: Any]
        else {
            completion(.failure(FissionStripePaymentsError.invalidPayload))
            return
        }

        StripeAPI.defaultPublishableKey = publishableKey
        var configuration = PaymentSheet.Configuration()
        configuration.merchantDisplayName = paymentRequest["merchant_display_name"] as? String ?? "Merchant"
        let metadata = paymentRequest["metadata"] as? [String: Any] ?? [:]
        let countryCode = metadata["country_code"] as? String
        if let merchantId = metadata["apple_pay_merchant_identifier"] as? String,
           let countryCode,
           !merchantId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            configuration.applePay = .init(merchantId: merchantId, merchantCountryCode: countryCode)
        }
        let paymentIntentId = Self.paymentIntentId(from: clientSecret)
        let intentKind = session["intent_kind"] as? String ?? "payment"

        DispatchQueue.main.async {
            guard let root = UIApplication.shared.connectedScenes
                .compactMap({ $0 as? UIWindowScene })
                .flatMap({ $0.windows })
                .first(where: { $0.isKeyWindow })?
                .rootViewController else {
                completion(.failure(FissionStripePaymentsError.missingRootViewController))
                return
            }

            let paymentSheet: PaymentSheet
            if Self.isSetupIntent(intentKind) {
                paymentSheet = PaymentSheet(setupIntentClientSecret: clientSecret, configuration: configuration)
            } else {
                paymentSheet = PaymentSheet(paymentIntentClientSecret: clientSecret, configuration: configuration)
            }
            paymentSheet.present(from: root) { result in
                switch result {
                case .completed:
                    completion(Self.encodeOutcome(["Completed": ["provider_reference": paymentIntentId]]))
                case .canceled:
                    completion(.success(Data("\"Cancelled\"".utf8)))
                case .failed(let error):
                    completion(Self.encodeOutcome(["Failed": ["code": "stripe_payment_sheet_failed", "message": error.localizedDescription]]))
                }
            }
        }
    }

    private static func paymentIntentId(from clientSecret: String) -> String {
        guard let range = clientSecret.range(of: "_secret_") else {
            return "stripe_payment_intent"
        }
        return String(clientSecret[..<range.lowerBound])
    }

    private static func isSetupIntent(_ value: String) -> Bool {
        let normalized = value.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return normalized == "setup"
    }

    private static func encodeOutcome(_ value: [String: Any]) -> Result<Data, Error> {
        do {
            return .success(try JSONSerialization.data(withJSONObject: value))
        } catch {
            return .failure(error)
        }
    }
}

enum FissionStripePaymentsError: Error {
    case invalidPayload
    case missingRootViewController
}
